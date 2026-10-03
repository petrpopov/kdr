//! Бой: броски и гранаты.

use crate::level::scene::*;

impl GameScene {
    /// The ring of orange lights under the SELECTED body — `small_selection` of `3DEffects.txt`,
    /// two `SelectionEffect` layers over one centre.
    ///
    /// The art and every number are the shipped data's ([`crate::level::particles::SelectionParams`]
    /// carries the table and the disassembly of the motion). What is NOT the original's is **who
    /// asks for it**, and that is stated plainly here rather than dressed up:
    ///
    /// ⛔ **UNRESOLVED in the engine.** The one consumer of the string `small_selection` is
    /// `sub_449A90` = `RealEntity`/`Person`/`Vehicle` slot 24 (`SetEffect(slot, action)`), slot `3`
    /// being the ring. But it has zero direct callers; of the 60 indirect `call [reg+0x60]` sites
    /// not one passes the literal `3`; and the flag those sites are guarded by is raised only inside
    /// `sub_4444A0` and `sub_449A90` themselves, while the constructors clear it. The chain closes
    /// on itself, so by the corpus the subsystem is unreachable — which cannot be true, because the
    /// owner photographed the ring in the running original. The selection chain this port does model
    /// (`Selector` → `SetActive` → event `11`) never touches slot 24, so the ring does not hang off
    /// it either. Full write-up and the next lead (a Frida hook on `sub_49EA10`, the spawn-by-name)
    /// are in `docs/audit/recon-selection-marker.md`.
    ///
    /// ⇒ **this port drives it from the selection**, which is what the player sees the original do.
    /// Recorded in `oracle/KNOWN_DIVERGENCES.md` as a port decision, not passed off as recon.
    ///
    /// Returns nothing when the level has no selection, when the table carries no
    /// `small_selection`, or when the selected body has no placement — the same silent-skip rule
    /// `set_event_effect_sprites` already applies to a material the level never registered.
    #[must_use]
    /// Шаг 3: спрайт-маркер летящей гранаты — заглушка ПОЛИГОНА полёта.
    ///
    /// У оригинала летит МОДЕЛЬ предмета (`sub_537C50` = `item_model`, колонка `trace_effect`
    /// движком не читается); у порта временного скин-инстанса для предмета нет, поэтому по
    /// полилинии ([`grenade::Flight`]) едет один яркий спрайт. Расхождение записано в
    /// `oracle/KNOWN_DIVERGENCES.md`. Материал — тот же зарегистрированный, что у кольца
    /// выделения: канал [`Self::selection_ring_sprites`] проверен, любые другие материалы
    /// пришлось бы сначала регистрировать в атласе.
    pub(in crate::level::scene) fn grenade_flight_sprites(
        &self,
    ) -> Vec<(String, Vec<crate::level::particles::ParticleSprite>)> {
        // Глазная доводка 10.09 («жёлтый шарик»): материал маркёра — ПЕРВЫЙ слой системы
        // `trace_effect` САМОЙ гранаты (колонка grenades.txt, напр. trace_parabola_gray →
        // материал tracer_gray_rocket_smoke). Прежний материал кольца выделения рисовал
        // ярко-жёлтый шар. Системы у гранаты нет (прочерк/нет в таблице) — маркёр не рисуется:
        // у оригинала летит МОДЕЛЬ (fiery_granade.skel, см. KNOWN_DIVERGENCES), а не частица.
        let mut groups: Vec<(String, Vec<crate::level::particles::ParticleSprite>)> = Vec::new();
        for throw in &self.active_throws {
            let Some((flight, started)) = throw.flight.as_ref() else {
                continue;
            };
            let Some(def) = self
                .effect_table
                .effects(&throw.grenade.trace_effect)
                .first()
                .cloned()
            else {
                continue;
            };
            let t = (self.clock_seconds - started).clamp(0.0, flight.duration);
            // Линейная интерполяция по полилинии `sub_40DA40`: узлы пишутся на каждом шаге
            // интегрирования, так что ломаная и есть траектория оригинала.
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
            // Голова дуги + короткий затухающий хвост из недавних точек: читается как полёт,
            // а не одинокая пуля-спрайт.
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

    /// M11-fix wave 3: the world point a throw or a shot is aimed at when the target is a BODY --
    /// that body's own position, which is what `sub_5B6E20` reads (`sub_546990` on the target
    /// entity) before handing it to `sub_5AE600`.
    ///
    /// Deliberately NOT the eye-height point [`Self::fire_between`] builds for the line of fire: a
    /// blast is measured from where the grenade lies to where each body stands
    /// ([`crate::logic::blast::deliver`] measures to `BlastTarget::position`), so raising the aim
    /// would put every body a constant distance further from every blast.
    pub(in crate::level::scene) fn body_aim_point(&self, index: usize) -> Option<[f32; 3]> {
        self.try_body(index).map(|placement| placement.position)
    }

    /// M11-fix wave 3 (audit F2): the SELECTED body throws the grenade in its hands at whatever the
    /// cursor is over -- the `V` key.
    ///
    /// ⚠️ **The key is this port's own**, on exactly the same standing as `KeyB` (gait), `KeyC`
    /// (stance), `KeyM` (fire mode) and `KeyH` (medikit) already are. The original has no hotkey
    /// here either: a throw starts from the bottom panel, which puts the cursor into
    /// `GrenadeThrowManager`'s own aiming mode, and this port has neither an interface nor a cursor
    /// manager for it (`crate::logic::cursor_manager`'s own doc: six of the original's thirteen
    /// managers exist here and none of them is a throw cursor). `V` is unbound and is the initial of
    /// nothing in particular -- the mnemonic letters `G` (overlay) and `T` (tactical cursor) have
    /// been bound since M2/M5 and rebinding a tested key to free a letter is the worse trade.
    ///
    /// Unlike firing, the cursor may be over a HEX rather than a body: the original throws at a
    /// POINT (`sub_567EE0` takes one straight off the command, `this+4..12`), so aiming at empty
    /// ground is the throw's normal case and not a degenerate one.
    pub(in crate::level::scene) fn throw_at_cursor(&mut self) -> bool {
        // P1-17: `ThingThrowManager` is reached only through the skipped input branch --
        // [`Self::player_input_locked`].
        if self.player_input_locked() {
            return false;
        }
        let Some(thrower_index) = self.selected else {
            eprintln!(
                "kdr level {}: no body selected to throw with",
                self.level_name
            );
            return false;
        };
        let aim = match self.cursor_pick {
            Some(Pick::Body { id, .. }) => match self.body_aim_point(id as usize) {
                Some(point) => point,
                None => return false,
            },
            // Метнуть можно и В named-объект — точка попадания луча и есть цель.
            Some(Pick::Named { point, .. }) | Some(Pick::Hex { point, .. }) => point,
            Some(Pick::Miss { .. }) | None => {
                eprintln!(
                    "kdr level {}: the cursor is over nothing to throw at",
                    self.level_name
                );
                return false;
            }
        };
        self.throw_between(thrower_index, aim)
    }

    /// M11-fix wave 3 (audit F2): one body throws its ACTIVE throwable item at a world point, and
    /// the blast reaches every living body around it.
    ///
    /// **The item is [`Self::throw_item_slot_of`]** ≙ `sub_516A10(inv, 772)`, the
    /// call `ThingThrowManager` (`sub_5AE600`) opens with — not the hands. A camera or a shield
    /// passes the same mask in the original; this port has throw ARITHMETIC only for a grenade, so
    /// the two other bits get as far as the `grenades.txt` lookup below and are refused there. That
    /// is a gap in the arithmetic, not in the source of the item.
    ///
    /// This is the whole `ThrowActivity` -> `GrenadeThrowManager` -> `ParadiseExpMan` chain, as much
    /// of it as this port has arithmetic for:
    ///
    /// ```text
    /// grenade::max_throw_distance   -- sub_527CC0, may this body reach that far
    /// grenade::throw_accuracy_percent + effective_scatter_radius -- sub_527310 * 0.01f, then 1 - p
    /// grenade::scatter_landing      -- sub_5BC640, TWO draws, where it actually falls
    /// explosion::Blast::from_grenade -- sub_537850 + sub_5BE550 + sub_521550, radius and damage
    /// blast::deliver                -- sub_401760, the per-body falloff and the three entries
    /// ```
    ///
    /// # What is NOT modelled, spelled out rather than guessed
    ///
    /// * **No move points are charged.** `grenades.txt` has an `mp_to_activate` column and every row
    ///   fills it (`handy_grenade` 15, `plasma_bomb` 30), and the loader stores it at the item
    ///   record's `+0x74` -- but the only accessor for that field, `sub_537FB0`, is read as a RANGE
    ///   by every one of its seven callers (`sub_5B3880` adds it to a magazine's range for a weapon
    ///   and swaps in `sub_527CC0` for a grenade), so it is a different table's field at the same
    ///   offset. The code that debits a throw was not found. Firing pays MP because `sub_53AFE0`
    ///   proves the price; a throw does not, so it is free until the debit is found -- the same
    ///   standing [`Self::use_medikit`] already records for the medikit.
    /// * **No flight, no bounce, no chain.** `sub_40DA40` builds a real parabola with
    ///   `grenade_max_bounce` bounces and traces it; this port detonates at the landing point
    ///   directly. So a grenade thrown into a wall goes off past the wall here, and the five
    ///   detonation entry points `sub_5BE6C0`'s trace outcome selects between (nothing / geometry /
    ///   entity / named object / sprites) collapse into one.
    /// * ~~**Scenery is not broken.**~~ больше не так -- разрушаемое ломается
    ///   ([`Self::smash_destructibles`], тот же предикат
    ///   [`crate::logic::explosion::Blast::breaks_body`] и [`crate::logic::explosion::MAX_CHAIN_DEPTH`]).
    /// * **The thrower is not excluded.** `sub_401760` walks the scene's entities and nothing in it
    ///   skips the one that threw; a grenade dropped at your own feet hurts you here too.
    /// * **Armour is not applied**, which is [`crate::logic::blast::BlastTarget`]'s own recorded
    ///   assumption, not a shortcut taken here.
    ///
    /// **(N3): `sub_5B5E50` — «безопасен ли бросок предмета в точку»**, вопрос акта
    /// атаки ИИ (`sub_5B6E20`) перед созданием `ThrowActivity`. Порядок шагов — по адресам:
    ///
    /// 1. **радиус** — `sub_537850` начинки ПРЕДМЕТА (`[fld dword ptr [ecx + 0x80]]`, колонка
    ///    `range` файла `grenades.txt` — та же, что [`crate::logic::explosion::Blast::from_grenade`]
    ///    берёт для взрыва), и ТОЛЬКО у человека: слот 5 таблицы нечеловека возвращает `0`
    ///    (`[ДИЗ 0x5B5E9D..0x5B5EA2]`), и радиус остаётся `0.0` — ни одна проверка расстояния
    ///    ниже не срабатывает. В порту «человек» — [`PopulationPlacement::role`] (`None` у
    ///    техники и торговцев); `item_range` подаёт вызывающий — у оригинала он точно так же
    ///    получает предмет (`a2`) от акта атаки и читает из него готовое слово; шов чтения —
    ///    [`AiWorld::fire`].
    /// 2. **×1.2 в ДВОЙНОЙ точности** — `[ДАН 0x697C08]` = `33 33 33 33 33 33 F3 3F` = `double
    ///    1.2`; `[ДИЗ 0x5B5EB6..0x5B5ECA]`: `cvtps2pd` → `mulsd` → `cvtpd2ps`. Не `f32 * 1.2f32`:
    ///    на `1.5` пути расходятся (`1.8` против `1.8000001`), и это закреплено тестом;
    /// 3. **самозапрет** — отказ, когда радиус СТРОГО больше дистанции(я, точка):
    ///    `[ДИЗ 0x5B5F14..0x5B5F21]` `comiss xmm1, xmm0` (радиус, расстояние) / `jbe` дальше /
    ///    `xor al, al`. Равенство бросок разрешает;
    /// 4. **пустое имя подкоманды актора — сразу «можно»**: имя заполняется ПОСЛЕ самозапрета
    ///    (`[ДИЗ 0x5B5F64..0x5B5F94]`) и только у стороны `2`/`8` с контекстом; осталось пустым —
    ///    обход не запускается вовсе. Игрок (сторона `4`) всегда проходит здесь;
    /// 5. **обход подкоманды** ([`Self::subteam_walk`], тот же `(0x700, 0x0A, 0x3B0000)`):
    ///    сосед ближе радиуса от ТОЧКИ (тот же строгий `comiss`, `[ДИЗ 0x5B606B]`) и сторона
    ///    соседа ровно `8` или ровно `2` (`[ДИЗ 0x5B6084]`, `[ДИЗ 0x5B6090]`) — отказ.
    ///
    /// ⛔ **ДЕФЕКТ ОРИГИНАЛА ПЕРЕНЕСЁН БУКВАЛЬНО.** `[ДИЗ 0x5B6070]` `mov ecx, ebx` — в теле
    /// обхода контекст берётся у `ebx`, а это САМ БРОСАЮЩИЙ (`a1`), не сосед: `[ПСК]`
    /// `sub_403F70(v35, имя)` сравнивает имя подкоманды актора С САМИМ СОБОЙ, и имя соседа не
    /// читается никогда. Фактическое правило: **рядом с точкой любая сущность стороны `2`/`8`
    /// запрещает бросок**, чьей бы подкомандой она ни была. «Исправленная» версия (сравнение с
    /// именем соседа) — другой закон, и тест на ней краснеет
    /// (`a_nearby_civilian_of_another_faction_forbids_the_ai_throw`).
    ///
    /// Запись с пустым слотом реестра у оригинала читала бы нулевой указатель
    /// невыносимое; здесь тихое
    /// «можно», решение порта.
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
        // 1. радиус: человек — из начинки предмета, не человек — 0.0.
        let raw_radius = if placement.role.is_some() {
            item_range
        } else {
            0.0
        };
        // 2. ×1.2 в двойной точности, результат обратно в `float`.
        let radius = (f64::from(raw_radius) * 1.2) as f32;
        // 3. самозапрет: радиус СТРОГО больше дистанции(я, точка).
        if radius > distance3(placement.position, point) {
            return false;
        }
        // 4. пустое имя подкоманды — объекта нет, обход не запускается.
        if placement.subteam.is_empty() {
            return true;
        }
        // 5. обход: сосед ближе радиуса от ТОЧКИ и стороны `2`/`8` — отказ. Сравнения имён здесь
        // НЕТ: у оригинала оно сравнивает имя актора с самим собой (дефект, дока выше).
        for (_, entry) in self.entities.walk(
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

    /// Returns `false` when nothing was thrown: no `unit_inv.txt`, a dead thrower, no throwable
    /// active item, no `people.txt` stats to throw with, or the point out of reach.
    pub(in crate::level::scene) fn throw_between(
        &mut self,
        thrower_index: usize,
        aim: [f32; 3],
    ) -> bool {
        if self.is_gone(thrower_index) {
            eprintln!(
                "kdr level {}: body {thrower_index} is dead and cannot throw",
                self.level_name
            );
            return false;
        }
        let Some(inv) = self.unit_inv else {
            eprintln!(
                "kdr level {}: no unit_inv.txt, no throw arithmetic",
                self.level_name
            );
            return false;
        };
        let Some(thrower) = self.try_body(thrower_index) else {
            return false;
        };
        // 2026-08-14 ≙ `sub_516A10(inv, 772)` -- the ACTIVE item filtered by the throwing mask
        // ([`Self::throw_item_slot_of`]), which is what `ThingThrowManager` (`sub_5AE600`) takes.
        // Was `carried::grenade_slot`, the hands and only the hands.
        let Some(slot) = Self::throw_item_slot_of(thrower) else {
            eprintln!(
                "kdr level {}: body {thrower_index} has no throwable active item",
                self.level_name
            );
            return false;
        };
        // Owned: the blast is delivered while the bodies of `self.entities` are being written back,
        // so nothing may still be borrowing `self.item_tables` through the record.
        let Some(grenade) = thrower
            .inventory
            .slot(slot)
            .and_then(|item| item.grenade(&self.item_tables))
            .cloned()
        else {
            eprintln!(
                "kdr level {}: body {thrower_index} holds a grenade no grenades.txt row backs",
                self.level_name
            );
            return false;
        };
        let (Some(strength), Some(dexterity)) = (thrower.strength, thrower.dexterity) else {
            eprintln!(
                "kdr level {}: body {thrower_index} has no strength/dexterity to throw with",
                self.level_name
            );
            return false;
        };
        // 3-D, exactly as `sub_5BC750` measures it: the squares of all three axis gaps, then one
        // square root.
        let from = thrower.position;
        let distance = {
            let (dx, dy, dz) = (aim[0] - from[0], aim[1] - from[1], aim[2] - from[2]);
            (dx * dx + dy * dy + dz * dz).sqrt()
        };
        let thrower_name = thrower.sys_name.clone();

        // Точность броска считается на ФАБРИКЕ (`sub_5B6E20`/`sub_567EE0`:
        // `sub_527310 * 0.01f`), и она же проверяет дальность до построения активности. Расход
        // ГЕНЕРАТОРА (оба draw разброса) остаётся на кадр 13 — `sub_5BC640` зовётся только там.
        let accuracy_percent =
            crate::logic::grenade::throw_accuracy_percent(&inv, dexterity, distance);
        if distance > crate::logic::grenade::max_throw_distance(&inv, strength) {
            eprintln!(
                "kdr level {}: throw {thrower_index} -> {aim:?} rejected: out of range \
                 ({distance:.1} units, acc {accuracy_percent}%)",
                self.level_name
            );
            return false;
        }
        let probability = attack::hit_probability(accuracy_percent);

        // Активность вместо мгновенного взрыва. `sub_5AE600` строит
        // `GrenadeThrowManager`+`ThrowActivity` (состояние 5); сам бросок, полёт и детонация
        // переезжают в [`Self::advance_active_throw`].
        self.active_throws.push(ActiveThrow {
            activity: throw_activity::ThrowActivity::new(thrower_index, aim, probability),
            grenade,
            thrower: thrower_index,
            slot,
            flight: None,
            detonate_at: None,
        });
        // п.31 аудита (§A8): бросок — тоже активность (`ActivityStatusSender`): флаги
        // автомата промахов гаснут, как и на старте ходьбы.
        self.shoot_voice_other_activity(thrower_index);

        eprintln!(
            "kdr level {}: THROW {thrower_index} ({thrower_name}) -> {aim:?}: \
             {distance:.1} units, acc {accuracy_percent}%, activity queued",
            self.level_name,
        );
        true
    }

    /// Шаги 2-4: кадр летящей гранаты — `sub_5BC8F0`, слот 1 `ThrowActivity`.
    ///
    /// Машина ([`throw_activity::ThrowActivity`]) даёт заказы:
    /// * [`ThrowOrder::Turn`] — доворот, тот же [`movement::step_turn`], что у выстрела;
    /// * [`ThrowOrder::Play`] — заказ клипа через [`Self::pending_throw_action`] и дедлайн из
    ///   длины клипа (`anim_seconds`);
    /// * [`ThrowOrder::ThrowNow`] — `sub_5BE6C0`: resolve разброса (оба draw), полёт-парабола
    ///   ([`grenade::flight`] по [`Self::world_trace`], константы `scripts/grenade.txt`), снятие
    ///   предмета с хранения (`sub_51F670`), и ПОРОГ ДЕТОНАЦИИ = длительность полёта (длина
    ///   эффекта полёта в `manager+52`; у выстрела ту же роль играет время прилёта пули).
    ///
    /// Затем детонация: часы СТРОГО больше порога — `sub_5BE9C0` рвёт гранату
    /// ([`Self::detonate_grenade`]). Активность живёт до детонации, даже когда машина уже в `2`.
    pub(in crate::level::scene) fn advance_active_throw(&mut self, dt: f32) {
        if self.active_throws.is_empty() {
            return;
        }
        let mut throws = core::mem::take(&mut self.active_throws);
        for throw in &mut throws {
            let clock = self.clock_seconds;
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
                            let (next, _) = movement::step_turn(current, facing, dt, self.anispeed);
                            self.set_body_facing(throw.thrower, next);
                        }
                    }
                    ThrowOrder::Play {
                        code,
                        sets_deadline,
                    } => {
                        let Some(action) = shoot_activity::anim_action(code) else {
                            // Код без строки (`sub_545CF0`'s `fldz`): ничего не играет, «act
                            // again at once».
                            if sets_deadline {
                                throw.activity.set_deadline(0.0);
                            }
                            continue;
                        };
                        // P7: тот же порядок, что у выстрела, — жребий варианта один
                        // раз на заказ, дедлайн по выбранному клипу, ранний выход гейта даёт
                        // clock+0 (`sub_448B40`'s early exit).
                        let switches = self.entities.payload(throw.thrower).map_or(true, |body| {
                            let current = body
                                .playing
                                .as_ref()
                                .map_or(SNAPSHOT_ACTION, |playing| playing.action());
                            crate::logic::idle::should_restart(current, action)
                        });
                        let clip = self.note_action_played(throw.thrower, action);
                        self.pending_throw_action = Some((throw.thrower, action, clip));
                        if sets_deadline {
                            let seconds = if switches {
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
                        self.release_grenade(throw.thrower, throw.slot, aim, &mut throw.flight);
                        if let Some((flight, started)) = throw.flight.as_ref() {
                            // Порог `manager+52`: длительность проигранного эффекта полёта.
                            throw.detonate_at = Some(started + flight.duration);
                        }
                    }
                }
            }
        }
        self.active_throws = throws;
        // Детонации в том же кадре, ПОСЛЕ тика всех машин — `sub_5BC8F0` зовёт `sub_5BE9C0`
        // после диспетчера. Часы СТРОГО больше порога: порог == часы всё ещё «в полёте».
        let mut remaining = Vec::new();
        for throw in core::mem::take(&mut self.active_throws) {
            match throw.detonate_at {
                Some(due) if self.clock_seconds > due => {
                    let (thrower, grenade) = (throw.thrower, throw.grenade.clone());
                    let landing = throw
                        .flight
                        .as_ref()
                        .map_or(throw.activity.aim, |(flight, _)| flight.landing);
                    // Глазная доводка 10.09: полилиния последнего полёта — приёмочный шов
                    // (запись здесь: ниже по ходу активность покидает очередь).
                    self.debug_last_flight =
                        throw.flight.as_ref().map(|(flight, _)| flight.clone());
                    self.detonate_grenade(thrower, &grenade, landing);
                    // Запись умирает вместе со взрывом: manager+60 = 0, state == 2 — активности
                    // больше нет.
                }
                _ => remaining.push(throw),
            }
        }
        self.active_throws = remaining;
    }

    /// W5a ≙ флаг `dword_70BE18` (`sub_40DA40`): физика гранаты инициализируется при ПЕРВОМ
    /// использовании, не при загрузке сцены. Читатель — [`crate::logic::grenade::load_physics`]
    /// (≙ `sub_40D840`: дефолты кода + перечитание `Scripts/grenade.txt`).
    pub(in crate::level::scene) fn grenade_physics(
        &mut self,
    ) -> crate::logic::grenade::GrenadePhysics {
        if self.grenade_physics.is_none() {
            self.grenade_physics = Some(crate::logic::grenade::load_physics(&self.assets));
        }
        self.grenade_physics.unwrap()
    }

    /// Кадр раскрытия руки — `sub_5BE6C0`, manager vtbl[2].
    ///
    /// Resolve разброса (оба draw — тот же вызов, что был в [`Self::throw_between`]), ПОЛЁТ по
    /// параболе ([`grenade::flight`], шаг-рейкаст по [`Self::world_trace`], константы
    /// `scripts/grenade.txt` через [`Self::grenade_physics`] ≙ ленивый `sub_40D840`) и снятие
    /// предмета с хранения (`sub_516A10` + `sub_51F670` — первое действие оригинального слота).
    /// Эффект полёта — спрайт-маркер по полилинии ([`Self::grenade_flight_sprites`]), его
    /// длительность и есть порог детонации.
    pub(in crate::level::scene) fn release_grenade(
        &mut self,
        thrower: usize,
        slot: usize,
        aim: [f32; 3],
        flight: &mut Option<(crate::logic::grenade::Flight, f32)>,
    ) {
        let Some(inv) = self.unit_inv else {
            return;
        };
        let Some(placement) = self.try_body(thrower) else {
            return;
        };
        // Точка вылета — НАД полом, как дуло у выстрела. У оригинала трассер строится от
        // `manager+16..24` (точка B), чей писатель не разведан (хвост §7 аудита KDR-49), но
        // старт с уровня ног кладёт НАЧАЛО дуги на 4e-5 НИЖЕ поверхности пола — один-сторонние
        // треугольники оттуда не ловятся, и граната проваливается сквозь мир до потолка
        // времени. Высота глаз — тот же литерал, которым порт поднимает дуло (`vision::eye_height`).
        let mut from = placement.position;
        from[2] = vision::eye_height(
            placement.position[2],
            placement.stance == movepoints::Stance::Crouch,
        );
        let (Some(strength), Some(dexterity)) = (placement.strength, placement.dexterity) else {
            return;
        };
        let distance = {
            let (dx, dy, dz) = (aim[0] - from[0], aim[1] - from[1], aim[2] - from[2]);
            (dx * dx + dy * dy + dz * dz).sqrt()
        };
        let resolved =
            match blast::resolve_throw(&inv, dexterity, strength, distance, aim, &mut self.rng) {
                Ok(resolved) => resolved,
                Err(rejected) => {
                    eprintln!(
                        "kdr level {}: grenade {thrower} release rejected: {rejected:?}",
                        self.level_name
                    );
                    return;
                }
            };
        // Граната покидает руку в кадре броска, что бы ни было дальше — `sub_5BE6C0` снимает её
        // первым делом.
        if let Some(body) = self.try_body_mut(thrower) {
            body.inventory.take(slot);
        }
        // Полёт: один прогон, `sub_520FE0` -> `sub_40DA40`. Шаг-рейкаст — только геометрия
        // уровня, сущности не задеваются.
        // Глазная доводка 10.09: точка прицела поднимается ДО ТРАССИРУЕМОЙ поверхности
        // (вниз-луч). Логический z клетки бывает НИЖЕ виденного пола (0.0999 против 0.11 на
        // china_town) — дуга «прокусывает» пол за ~0.15 до цели, и первый отскок начинается
        // у порога, а не в точке прицела.
        let mut aim = resolved.landing;
        if let Some(hit) =
            self.world_trace
                .cast([aim[0], aim[1], aim[2] + 2.0], [0.0, 0.0, -1.0], 50.0)
        {
            aim[2] = aim[2].max(hit.point[2]);
        }
        let started = self.clock_seconds;
        let physics = self.grenade_physics();
        let computed = {
            let trace = &self.world_trace;
            let mut step = |origin: [f32; 3], direction: [f32; 3], max_distance: f32| {
                trace
                    .cast(origin, direction, max_distance)
                    .map(|hit| (hit.point, hit.normal, hit.distance))
            };
            crate::logic::grenade::flight(from, aim, inv.grenade_max_bounce, &physics, &mut step)
        };
        eprintln!(
            "kdr level {}: grenade {thrower} released: scatter r {:.2}, landed {:?}, \
             flight {:.2}s, {} bounces",
            self.level_name,
            resolved.scatter_radius,
            computed.landing,
            computed.duration,
            computed.bounces,
        );
        let line: Vec<String> = computed
            .nodes
            .iter()
            .map(|(t, p)| format!("{t:.2}:{},{},{}", p[0], p[1], p[2]))
            .collect();
        eprintln!("PROBE nodes: {}", line.join(" | "));
        *flight = Some((computed, started));
    }

    /// Детонация — `sub_5BE9C0`: эффект/звук/урон/двери/поджиг в КОНЕЧНОЙ точке
    /// полилинии, когда часы догнали порог. Механика взрыва — прежняя, перенесена из
    /// [`Self::throw_between`] без изменений (только точка и момент).
    pub(in crate::level::scene) fn detonate_grenade(
        &mut self,
        thrower_index: usize,
        grenade: &crate::logic::items::GrenadeInfo,
        landing: [f32; 3],
    ) {
        self.debug_last_blast = Some(landing);
        let Some(inv) = self.unit_inv.as_ref() else {
            return;
        };
        let blast = explosion::Blast::from_grenade(grenade, landing);
        // Every living body with an HP pool is a candidate; `blast::deliver` drops the ones outside
        // the radius itself. The thrower is in this list on purpose -- see this method's own doc.
        let targets: Vec<blast::BlastTarget> = self
            .bodies()
            .filter(|&(index, placement)| !self.is_gone(index) && placement.health.is_some())
            .map(|(index, placement)| blast::BlastTarget {
                id: index as u32,
                position: placement.position,
                resistances: placement.resistances,
                health: placement.health.unwrap_or(health::Health::full(0)),
            })
            .collect();
        let hits = blast::deliver(&blast, inv, &targets);
        // п.31 аудита (§A8): детонация — второй рассыльщик `sub_5BAF80` (`sub_5BE9C0`):
        // событие `1` (взрыв) с именем эффекта grenades.txt. Плазменная граната несёт
        // `hit_large_plasma_explosion` — ту самую строку, с которой `sub_583240` играет
        // «saw termoplasma exlosion» бросившему. Цели у груза нет (`0`) — бита «попал»
        // детонация не ставит; порядок против урона тот же, что у пуль (рассылка — хвост
        // `sub_5BA080`/`sub_5BE9C0`, после применения).
        self.shoot_snd_player_explosion(thrower_index, None, grenade.hit_effect.as_str());
        // The explosion's own sound, where it actually went off. Named by data end to end:
        // `grenades.txt`'s `hit_effect` column for the system, that system's `Sound File` cell for
        // the file. `hit_shine_explosion1` and its siblings carry no sound cell, so a grenade whose
        // effect names none is silent -- the shipped table's answer, not a gap here.
        self.play_effect_sound(&grenade.hit_effect.clone(), landing);
        // Блок D: и наконец ВИДЕН сам взрыв. `sub_5BE9C0` (детонация) читает `info + 0x84` =
        // `GrenadeInfo::hit_effect` и отдаёт строку в `sub_546EA0` -- ту перегрузку `play`,
        // которая САЖАЕТ ЭФФЕКТ НА ЗЕМЛЮ (`call 0x40E580` -> `fstp [ebp-4]`), а не оставляет его
        // на высоте удара. KDR-48 §1: маршрут Ground ([`effects::PlayRoute::Ground`]) -- ровно
        // набор `sub_49CE60`, из которого порождаются вспышки/искры/дым взрыва; путь попадания
        // (`sub_49F010`) эти id молча съел бы.
        self.play_explosion_effect(&grenade.hit_effect.clone(), landing);
        // Блок D:...а взрыв с типом урона `flame` вдобавок ПОДЖИГАЕТ ЗЕМЛЮ --
        // `ParadiseExpMan` (`sub_430BD0`) -> `DSBridge` слот 3 -> `FireMan` слот 3 (`sub_52CA00`).
        // `"ground_flame"` -- одна из ровно двух строк, зашитых во всё семейство эффектов
        // ([`effects::GROUND_FLAME`], VA `0x69135C`).
        //
        // Тип урона берётся из колонок урона гранаты: `sub_430BD0` идёт по слотам урона и
        // отправляет в `FireMan` слот с типом `6`, поэтому загорается от ЛЮБОГО огненного слота, а
        // не только от дополнительного. `DamageType::Flame` -- это и есть 6
        // (`logic::items::DamageType::code`, золотая таблица).
        //
        // ⚠️ Что `type == 6` -- это именно `flame`, разведка помечает как вывод из данных
        // (`sub_52FB70` не прочитан); порт полагается на собственное сопоставление колонок, которое
        // проверено тестом таблиц.
        if grenade.basic_damage_type == crate::logic::items::DamageType::Flame
            || grenade.additional_damage_type == crate::logic::items::DamageType::Flame
        {
            let ground = self.ground_z_at(landing);
            let clock = self.clock_seconds;
            // Радиус диска = радиус взрыва (`+0x18` блока параметров, `sub_52CA00`
            // считает от него `(int)(radius*0.8+1)` клиньев), amount = СЫРАЯ сумма flame-пары
            // БЕЗ затухания: `sub_430BD0` (строка 199) отдаёт слоту с kind == 6 ровно
            // `a3+28+8i+4` — то, что ляжет в RiskSiteImp+4 и станет уроном КАЖДОГО 5-го шага
            // ([ДИЗ] `sub_584A50`: величина из слота 1 источника, тип 6 захардкожен).
            let flame_kind = crate::logic::items::DamageType::Flame.code();
            let flame_amount = blast
                .damage
                .iter()
                .find_map(|&(kind, amount)| (Some(kind) == flame_kind).then_some(amount))
                .unwrap_or(0.0);
            // СТАТИЧЕСКИЙ (`self.grid`), не силёный грид: клетка посадки бывает заперта в
            // силёной таблице (мебель/закрытые двери -- все рёбра 100), и диск умирал в одной
            // клетке: огонь взрывался «на столе» и не расползался вовсе. Расползание огня --
            // статическая геометрия (z-гейты + евклид + базовые рёбра), как у `sub_55AB90`.
            let Self {
                effects,
                effect_table,
                grid,
                rng,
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
        // ...and the same blast blows open any door it reaches -- `sub_430BD0`'s own second act.
        self.blow_doors_open(&blast);
        // ...и ломает разрушаемое в радиусе -- фаза 1 того же `sub_430BD0`
        // (предикат [`explosion::Blast::breaks_body`], носитель готовил тестами ещё до
        // потребителя).
        self.smash_destructibles(&blast);

        eprintln!(
            "kdr level {}: BOOM: grenade of {thrower_index} went off at {landing:?}: \
             blast r {:.1}, dmg {:?}, {} bodies caught",
            self.level_name,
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
                // Same rule the shot path follows: the wound penalty moves with EVERY health change
                // (`treatment::StatPenalties::after_health_change`), off the pool this scene held.
                let delta = hit.health_after.current - before;
                body.stat_penalties
                    .after_health_change(delta, hit.health_after);
                body.health = Some(hit.health_after);
            }
            // п.24 аудита: и живые каналы той же парой (`sub_526BE0`).
            let delta = hit.health_after.current - before;
            self.wound_channels_after_health_change(index, delta, hit.health_after);
            eprintln!(
                "kdr level {}:   blast hit body {index}: {:.2} units out, falloff {:.4}, \
                 hp {before} -> {}{}{}",
                self.level_name,
                hit.distance,
                hit.falloff,
                hit.health_after.current,
                if hit.died { ", DEAD" } else { "" },
                if hit.torn_apart { ", TORN APART" } else { "" },
            );
            if hit.died {
                // A blast has an owner too: `ParadiseExpMan` carries the thrower down into the
                // same `sub_518BC0`, so a grenade kill is credited exactly like a bullet kill.
                self.retire_dead_body(index, hit.torn_apart, Some(thrower_index));
            }
            // Урон взрывом тоже БОЛЬШЕ не паникует — дверь «Блок F-b» снята решением
            // владельца 2026-09-09; панику оценивает только начало хода (`sub_5AD060`).
        }
        // M11: the same damage event that panics them raises "в меня стреляли" -- `sub_5A44A0` is a
        // listener on damage, not on shooting, so a blast reaches it exactly as a bullet does. It
        // has no single target, so only the `NEAR_MISS_RADIUS` half of the test applies, measured
        // from where the grenade actually landed.
        if !hits.is_empty() {
            self.note_shot_landed(thrower_index, landing, None);
        }

        // The move-range overlay was priced against a world where those bodies were still standing.
        self.anchored_overlay = None;
        self.grid_overlay_dirty = true;
    }
}

/// Одна летящая граната — `GrenadeThrowManager` (`sub_5BE4D0`) + `ThrowActivity`
/// (`sub_5BC4A0`) этой сцены.
pub(in crate::level::scene) struct ActiveThrow {
    /// Машина [`throw_activity::ThrowActivity`] — поворот, замах (12), бросок (13).
    pub(in crate::level::scene) activity: throw_activity::ThrowActivity,
    /// Строка `grenades.txt` брошенного: урон/эффекты нужны в кадре детонации, а слот к тому
    /// моменту уже пуст (`sub_5BE6C0` снимает предмет с хранения, `sub_5BE9C0` уничтожает).
    pub(in crate::level::scene) grenade: crate::logic::items::GrenadeInfo,
    /// Бросающий — владелец активности (`activity+44`) и хозяин урона взрыва.
    pub(in crate::level::scene) thrower: usize,
    /// Слот, из которого предмет снимается в кадре броска (`sub_51F670`).
    pub(in crate::level::scene) slot: usize,
    /// Полёт, посчитанный в кадре броска (`sub_40DA40`): полилиния + момент старта на часах
    /// сцены — для спрайт-маркера полёта. `None`, пока кадр 13 не наступил.
    pub(in crate::level::scene) flight: Option<(crate::logic::grenade::Flight, f32)>,
    /// Отложенная детонация: порог `GrenadeThrowManager+52` — длительность проигранного эффекта
    /// полёта; взрыв, когда часы сцены СТРОГО больше (`sub_5BE9C0`). `None` до кадра броска.
    pub(in crate::level::scene) detonate_at: Option<f32>,
}
