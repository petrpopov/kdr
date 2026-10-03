//! Реализация `AiWorld` для `GameScene`.

use crate::level::scene::*;

/// The scene AS the AI sees it -- the world a computer side's behaviour tree thinks with.
///
/// Everything here is a read or an action this scene already had; the trait exists so
/// [`crate::logic::ai_turn`] can be tested against a table of numbers instead of a level, and so
/// the AI cannot grow its own private rules for firing or walking.
impl AiWorld for GameScene {
    fn in_combat(&self) -> bool {
        self.combat_mode
    }

    /// Every living body of the side, in walk order. A dead body has nothing left to play out.
    fn side_bodies(&self, side_code: i32) -> Vec<usize> {
        let Some(side) = turn::Side::from_code(side_code) else {
            return Vec::new();
        };
        self.bodies()
            .filter(|(_, placement)| turn::side_of_team(&placement.team) == Some(side))
            .filter(|(_, placement)| !placement.is_gone())
            .map(|(index, _)| index)
            .collect()
    }

    fn sense(&self, body: usize) -> ai_turn::Sensed {
        let Some(placement) = self.try_body(body) else {
            return ai_turn::Sensed::default();
        };
        // M9: a vehicle's gun is its `tech.txt` row, not something in its hands.
        let has_usable_weapon = Self::body_weapon(placement, &self.item_tables).is_some();
        let own_target = self.ai_target_for(body);
        // (N3): `sub_5B4AC0` -- the GROUP's visible-enemy set, asked in `thinkBase`'s own
        // branch order (only when the body's own set came back empty) and, on a hit, feeding the
        // body its target: the set holds entity numbers, and `FixedEnemyNode::thinkBase` engages
        // one of them like any other enemy (`sub_5B6130`'s range gate and all). The FIRST number
        // is the set's own iteration order (`std::set`, ascending); which of them the engine hands
        // the body was not read -- recorded in `oracle/KNOWN_DIVERGENCES.md`.
        let group_target = if own_target.is_none() && !placement.subteam.is_empty() {
            self.group_visible_hostiles(&placement.subteam)
                .into_iter()
                .next()
        } else {
            None
        };
        let target = own_target.or(group_target);
        ai_turn::Sensed {
            // (G3): busy — ПЕР-ТЕЛЬНЫЙ вопрос. `sub_5B8750` читает слот
            // `+0x10` КОНКРЕТНОГО узла: BUSY-кадр у узла, чья активность играет, а не у всей
            // стороны. Прежний глобальный ответ (`activity_in_flight()`) морозил решения
            // ВСЕХ тел из-за ходьбы одного; теперь ходьба тела A держит курсор на A
            // ([`crate::logic::ai_turn::AiSide::tick`] через [`AiWorld::activity_owner`]),
            // а чужие узлы не мучаются ложным busy.
            // (P1-16): ходьба, доворот и выстрел — три класса одного слота, и
            // `sub_5B8750` не различает, какой в нём; см. [`Self::activity_owner`].
            // по-прежнему НЕ `player_input_locked` -- тот спрашивает и чей ход, что
            // для ИИ всегда ложно и морозил бы каждую компьютерную сторону.
            previous_action_busy: self.activity_of_body(body),
            // Move points left. See `ai_node::Inputs::can_act`'s own warning about this standing in
            // for two different questions of the original.
            can_act: placement.current_mp.unwrap_or(0) > 0,
            // `sub_5B60F0` — «человек ли И сидит ли» (`GraphHuman+48 == 1`). У
            // техники человека нет — всегда `false`, как у оригинала.
            is_sitting: !placement.is_vehicle && placement.stance.is_crouching(),
            has_usable_weapon,
            target,
            aimed_at_target: target.is_some_and(|target| self.ai_can_fire(body, target)),
            // The engine's own 6-degree angle test, asked separately from "can I fire" --
            // see `Sensed::turned_onto_target`. A body with no target counts as turned, so the
            // field never holds a turn open for a body with nothing to aim at.
            turned_onto_target: target.is_none_or(|target| self.is_aimed_at(body, target)),
            // `route_to_target` — настоящая достижимость цели волной
            // [`Self::ai_hex_reachable`] (PassField от тела), а не «есть движение и MP».
            // Флуд запускается только для тел с целью и живым бюджетом.
            route_to_target: target.is_some()
                && placement.movement.is_some()
                && placement.current_mp.unwrap_or(0) > 0
                && target
                    .and_then(|target| self.body_hex(target))
                    .is_some_and(|hex| self.ai_hex_reachable(body, hex)),
            // `at_home` — «тело на своей спавн-клетке»
            // (`thinkReturn2Base`'s `+44/+48`, записанный конструктором класса из клетки
            // старта; у порта это [`PopulationPlacement::spawn_hex`]). Прежняя константа
            // `true` мгновенно сваливала `Return2Base` в `Base` — состояние не жило.
            at_home: placement.hex == placement.spawn_hex,
            // Only the two patrolling behaviours of `ai.txt` walk when idle. `fixed` stands
            // its ground by name, and the civilian behaviours (`randomNPC`, `indifferent`,
            // `alarmist`, the bots) have their own nodes this port does not model at all.
            patrols: matches!(
                placement.behaviour,
                ai_table::Behaviour::Patrol | ai_table::Behaviour::PatrolTech
            ),
            // M11: `assault`/`assaulttech` is a DIFFERENT node class (`AssaultEnemyNode`,
            // `sub_5A4560`), not a mode of the fixed leaf -- nine states against six, two pursuit
            // triggers the fixed class has none of, and no return-to-post state anywhere. It is
            // also the heaviest combat behaviour in the shipped data: 125 of the 787 placements
            // across all 31 maps, 3.3x as many as `fixed` (38).
            assault: matches!(
                placement.behaviour,
                ai_table::Behaviour::Assault | ai_table::Behaviour::AssaultTech
            ),
            // хвост: `assaulttech` — тот же узел, но attack-тело своё (`5AB170`
            // против `5A5B10`): без гранатного гейта и без осанки по здоровью.
            assault_tech: placement.behaviour == ai_table::Behaviour::AssaultTech,
            // M11: the two pursuit triggers. Both are flags on the node in the original
            // (`+68` and `+48`); see `PopulationPlacement::shot_at_from` for why this port keeps
            // them on the body.
            shot_at: placement.shot_at_from.is_some(),
            enemy_reported: placement.reported_enemy_at.is_some(),
            // (N3): whose report `target` carries, when it came from the group -- see the
            // group question at the top of this method and `Sensed::group_spotted_enemy`.
            group_spotted_enemy: group_target.is_some(),
            // The per-node seams of the full behaviour tree. `next_target` is filled by
            // `AiSide::tick` against the node's own ignore list (the engine's `sub_5B7F10`
            // difference); `shot_fired_nearby` is the event-`6` handler's own question -- a shot
            // landed ON the body or within 5.0 of it (`shot_at_from` is written on exactly that
            // test, `PopulationPlacement::shot_at_from`).
            next_target: None,
            shot_fired_nearby: placement.shot_at_from.is_some(),
            // `sub_5B8840(this+64)` — «нести меньше двух аптечек И есть
            // лежащая на земле» (`sub_5B5740(body, 32) < 2 && sub_5B57C0(body, &cell, 32)`).
            kit_site: self.ai_kit_site(placement),
            // `sub_5B59A0(body, &cell)` — ближайший лежащий предмет
            // классов 1|2|4, без ограничения радиуса.
            weapon_site: self.ai_nearest_ground_hex(placement, ai::GROUND_CLASS_WEAPONISH),
            // Входы патрульного класса — граната/аптечка в запасе,
            // раненый союзник, ближайший предмет классов 35 (`sub_5B57C0(me, 35)`).
            has_grenade: placement
                .inventory
                .iter_items()
                .any(|(_, item)| item.matches_class(carried::class::GRENADE)),
            has_medikit: placement
                .inventory
                .iter_items()
                .any(|(_, item)| match item {
                    carried::Carried::Medikit { charge, .. } => charge.is_some_and(|c| c > 0),
                    _ => false,
                }),
            wounded_ally: self.ai_wounded_ally(body),
            item_site: self.ai_nearest_ground_hex(placement, ai::GROUND_CLASS_RALLY),
            // Снова смотрим на курс расстановки? Порог тот же, что у
            // доворота на цель — `dword_7088D0` = 6° ([`activity::AIM_EPSILON`]).
            at_spawn_heading: activity::is_turned_onto(
                placement.spawn_facing_degrees.to_radians(),
                placement.facing_degrees.to_radians(),
            ),
            // M11: `thinkAttack`'s `+84/+88`, which becomes the cell an assault body chases the
            // moment its target is gone. Without it the chase would have nowhere to go.
            target_hex: target.and_then(|target| self.body_hex(target)),
            // M12 (P1-11): `sub_5B6130` -- the RANGE half of it, which is all this port can answer.
            // Same number and same planar distance the four comparators gate on, so a guard that
            // stays put is one whose own cell would have won its comparator's range test anyway.
            // Гранатная половина гейта дочитана ([СЕГ]) — граната в руках
            // мерит позицию дальностью БРОСКА (`dist <= max(throw-1, 1)`), а не дальностью
            // ствола; см. `ai::ai_position_suitable`.
            target_in_weapon_range: target.is_some_and(|target| {
                self.try_body(target)
                    .is_some_and(|victim| self.ai_position_suitable(placement, victim))
            }),
            // M9: the civilian factory's own types get civilian nodes. Before this every one of
            // them was handed a combat leaf, which saw "no weapon", went to `thinkWeaponSearch`
            // and stayed there -- nine bodies on `h_house` that never moved all battle.
            tech: placement.is_vehicle,
            civilian: match &placement.behaviour {
                ai_table::Behaviour::RandomNpc(spread) => {
                    Some(ai_turn::CivilianBehaviour::Wanders { spread: *spread })
                }
                ai_table::Behaviour::Indifferent => Some(ai_turn::CivilianBehaviour::Indifferent),
                // M12 (P1-14): the five classes that used to come through as `Still`, which was a
                // stand-in and said so. They have their own machines now
                // (`crate::logic::ai_bot`, `ai_bus`, `ai_civil`) -- 43 placements of the shipped
                // data between them.
                ai_table::Behaviour::AdvertisingBot => Some(ai_turn::CivilianBehaviour::Bot {
                    kind: ai_bot::BotKind::Advertising,
                }),
                ai_table::Behaviour::TradingBot => Some(ai_turn::CivilianBehaviour::Bot {
                    kind: ai_bot::BotKind::Trading,
                }),
                ai_table::Behaviour::RepairBot => Some(ai_turn::CivilianBehaviour::Bot {
                    kind: ai_bot::BotKind::Repair,
                }),
                ai_table::Behaviour::Bus(_) => Some(ai_turn::CivilianBehaviour::Bus),
                ai_table::Behaviour::Alarmist => Some(ai_turn::CivilianBehaviour::Alarmist),
                _ => None,
            },
            mood: match placement.panic.state() {
                panic::PanicState::Normal => ai_turn::Mood::Normal,
                panic::PanicState::Shock => ai_turn::Mood::Frozen,
                panic::PanicState::Panic => ai_turn::Mood::Fleeing,
                panic::PanicState::Berserk => ai_turn::Mood::Berserk,
            },
        }
    }

    /// Охота state `9` мирного (`sub_599EA0`, else-ветка, [СЕГ]) — первый
    /// ДОСТИЖИМЫЙ лежащий ствол В РУКИ (`sub_516F50(container, 3, item)`). Сканирование —
    /// волна-A `sub_5B57C0` (ближайший по планарной дистанции), достижимость — `sub_527F80`,
    /// у порта PassField ([`Self::ai_hex_reachable`]). Цены MP тело `sub_599EA0` не списывает.
    fn civilian_take_ground_weapon(&mut self, body: usize) -> bool {
        let Some(placement) = self.try_body(body) else {
            return false;
        };
        let Some(cell) = self.ai_nearest_ground_hex(placement, carried::class::WEAPON) else {
            return false;
        };
        if !self.ai_hex_reachable(body, cell) {
            return false;
        }
        // Первый лежащий ствол на этой клетке — в РУКИ (группа 3).
        let sealed = self.sealed_grid.clone();
        let taken = self
            .world_drops
            .iter()
            .find(|(_, ground)| {
                if !ground.item.matches_class(carried::class::WEAPON) {
                    return false;
                }
                let Some(sealed) = sealed.as_ref() else {
                    return false;
                };
                let (x, y) =
                    crate::logic::hex::world_to_hex_coords(ground.position[0], ground.position[1]);
                let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else {
                    return false;
                };
                sealed.index(x, y) == Some(cell)
            })
            .map(|(entry, _)| entry);
        let Some(entry) = taken else {
            return false;
        };
        let Some(item) = self.world_drops.take(entry) else {
            return false;
        };
        if let Some(live) = self.try_body_mut(body) {
            let _ = live
                .inventory
                .insert(crate::logic::death::Group::Hands, item.item);
        }
        true
    }

    /// per-target re-ask of [`Sensed::aimed_at_target`] — трейт-шов, который сцена
    /// прежде оставляла на умолчании `false`: при пере-фокусе узла на другую видимую цель
    /// «прицелен» всегда отвечал «нет», и пере-фокусированное тело не стреляло вовсе. Ответ —
    /// тот же [`Self::ai_can_fire`], что строит `sense`; линии огня в нём нет (см. его доку).
    fn aimed_at(&self, body: usize, target: usize) -> bool {
        self.ai_can_fire(body, target)
    }

    /// per-target re-ask угла — та же проверка 6°, что в `sense`
    /// ([`Self::is_aimed_at`]); умолчание трейта (`true`) эту сцену отвечало бы нечестно.
    fn turned_onto(&self, body: usize, target: usize) -> bool {
        self.is_aimed_at(body, target)
    }

    fn fire(&mut self, body: usize, target: usize) -> bool {
        // (N3): подветка броска акта атаки ИИ `sub_5B6E20` — перед созданием
        // `ThrowActivity` он спрашивает `sub_5B5E50` «безопасен ли бросок»
        // ([`Self::throw_is_safe`]; у оригинала вызывающий ровно один), подавая предмет, который
        // сам уже достал. Отказ не бросает — `false`, и машина листает остальные действия кадра.
        // Дверь ИИ нарочно, а не общий [`Self::fire_between`]: путь игрока (`sub_567EE0`) этой
        // проверки не делает. Предмет без строки `grenades.txt` (камера/щит проходят ту же маску)
        // вопроса не получает вовсе — радиуса у порта для него нет, и он отражён в доке
        // [`Self::throw_is_safe`].
        let item_range = self
            .try_body(body)
            .and_then(|placement| {
                Self::throw_item_slot_of(placement).and_then(|slot| placement.inventory.slot(slot))
            })
            .and_then(|item| item.grenade(&self.item_tables))
            .map(|grenade| grenade.range as f32);
        if let Some(item_range) = item_range {
            if let Some(aim) = self.body_aim_point(target) {
                if !self.throw_is_safe(body, item_range, aim) {
                    eprintln!(
                        "kdr level {}: body {body} will not throw at {aim:?}: the blast would \
                         catch the group or a civilian",
                        self.level_name
                    );
                    return false;
                }
            }
        }
        // Аудит §7.2: `sub_5B6CA0(me, a2, a3)` — ОДИН бросок общего генератора
        // (`sub_510BE0`) перекатывает режим огня прямо перед выстрелом (`sub_489F90` пишет
        // `GraphHuman+84`, `sub_5B71A0` строит выстрел уже в нём). Пороги — константы вызовов
        // (`sub_59CEB0`: 80/15, `sub_5A00D0`: 5/10, `sub_5A5B10`: 30/15), техника режима не
        // перекатывает. Бросок только у СТВОЛЬНОЙ ветки: граната идёт мимо (`sub_5B71A0` без
        // `sub_5B6CA0`), поэтому проводка стоит ПОСЛЕ ветки броска. Побочный эффект живёт ровно
        // как у оригинала — поле тела меняется, следующий выстрел этого тела катит заново.
        let band = match self.try_body(body).map(|placement| &placement.behaviour) {
            Some(ai_table::Behaviour::Fixed) => Some(accuracy::AI_FIRE_BAND_FIXED),
            Some(ai_table::Behaviour::Patrol) => Some(accuracy::AI_FIRE_BAND_PATROL),
            Some(ai_table::Behaviour::Assault) => Some(accuracy::AI_FIRE_BAND_ASSAULT),
            _ => None,
        };
        if let Some(band) = band {
            let mode = accuracy::rolled_fire_mode(self.rng.next_f32(), band);
            if let Some(placement) = self.try_body_mut(body) {
                placement.fire_mode = mode;
            }
        }
        self.fire_between(body, target)
    }

    /// Гранатная ветка `thinkAttack` штурмовика (`5A5B10:375-381`, [HEXRAYS]):
    ///
    /// ```c
    /// v79 = sub_5B77E0(me, &AssaultWeaponComparator);   // штурмовое оружие — В РУКИ (побочка)
    /// if ( sub_5B7900(me)                                // граната есть → РУКИ НА ГРАНАТУ (побочка)
    ///      && ( v79 == 0                                 // штурмового оружия не нашлось
    ///           || sub_5B4310(me, target, враги) != 0 ) ) // или враги сбились в кучу
    ///     → вызывающий бросает (`sub_5B71A0`, он же путь выстрела)
    /// ```
    ///
    /// Обе половины гейта имеют побочки, поэтому шов один и меняет руки сам: на `true` граната
    /// УЖЕ в руках — следующий [`Self::fire`] уходит в бросок ([`Self::throw_item_slot_of`]
    /// видит руки при опущенном quick-access, т.е. у всякого ИИ-тела). На провал гейта тело
    /// повторяет `sub_5B77E0` (оружие возвращается в руки, граната — в рюкзак) и отвечает
    /// `false`: вызывающий падает к обычному выстрелу тем же кадром, как у оригинала.
    /// `sub_5B7900 == 0` (гранат нет) — руки не тронуты, `false`.
    fn arm_grenade(&mut self, body: usize, target: usize) -> bool {
        self.ai_arm_grenade(body, target)
    }

    fn approach(&mut self, body: usize, target: usize) -> bool {
        let Some((_hex, path)) = self.ai_route_toward(body, target) else {
            return false;
        };
        // Аудит §2.2: `sub_530FD0(&route, begin, begin + n/2)` — вызывающий
        // «подойдем поближе» (`Assault::thinkAttack`, interrupt `1`) стирает ПОЛОВИНУ маршрута.
        // У оригинала путь в векторе лежит target-first, стирается дальняя (целевая) половина,
        // тело идёт по ближним `ceil(n/2)` клеткам и встаёт на середине маршрута —
        // [`ai_node::half_route`] переносит это в портовый порядок хранения.
        self.start_ai_move(body, &ai_node::half_route(&path))
    }

    /// `sub_5B6D80` — «встать», да-ветка `sub_5B60F0` в `Fixed::thinkAttack` после
    /// исчерпания ignore-набора (аудит `2026-09-12-ai-inventory-finish.md` §2.1). Ровно тот же
    /// [`Self::set_stance`], которым пользуется кнопка позы: SimpleStand, цена по `unit_inv`,
    /// отказ при нехватке MP. `true` — стойка действительно сменилась.
    fn stand_up(&mut self, body: usize) -> bool {
        self.set_stance(body, movepoints::Stance::SimpleStand)
            .is_some_and(|change| change.changed)
    }

    /// Хвост (B6): `sub_5B6D30` — «сесть», если ещё не сидит. Ровно тот же
    /// [`Self::set_stance`], что у кнопки позы и у [`Self::stand_up`]: Crouch, цена по
    /// `unit_inv` (7 MP), отказ при нехватке MP/невозможности приседа (вид `can_crouch`,
    /// в скафандре не приседают — данные species). `true` — стойка сменилась; `false`
    /// включая «уже сидел» — `changed = false`, как no-op обёртки движка.
    fn sit_down(&mut self, body: usize) -> bool {
        self.set_stance(body, movepoints::Stance::Crouch)
            .is_some_and(|change| change.changed)
    }

    /// хвост: осанка штурмовика по здоровью (`sub_5A5B10`, `[ДИЗ 0x5A627F]`).
    /// `sub_510BE0` — доля здоровья 0..1 (`current/max`); `>= 0.6` → `sub_5B6D80`
    /// (встать), иначе → `sub_5B6D30` (сесть). Обе обёртки сами гейтят «уже в нужной
    /// стойке» ([`Self::set_stance`] отвечает `changed = false`), так что повторный вызов
    /// на каждом прицелившемся проходе бесплатен.
    fn stance_by_health(&mut self, body: usize) -> bool {
        let Some(placement) = self.try_body(body) else {
            return false;
        };
        const HEALTHY_FRACTION: f32 = 0.6; // байты `9a 99 19 3f` @ `0x683710`
        let healthy = placement.health.is_none_or(|health| {
            health.max <= 0 || {
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "the engine's own float division of two HP pools"
                )]
                let fraction = health.current as f32 / health.max as f32;
                fraction >= HEALTHY_FRACTION
            }
        });
        let requested = if healthy {
            movepoints::Stance::SimpleStand
        } else {
            movepoints::Stance::Crouch
        };
        self.set_stance(body, requested)
            .is_some_and(|change| change.changed)
    }

    fn reposition(&mut self, body: usize, target: usize, kind: ai_node::HexComparatorKind) -> bool {
        let Some(path) = self.ai_reposition_route(body, target, kind) else {
            return false;
        };
        self.start_ai_move(body, &path)
    }

    /// `sub_5B64B0` — подбор аптечек в радиусе 1.5 на клетке прибытия
    /// ([`Self::ai_pick_up_ground`], маска 32, в РЮКЗАК с ценой MP за каждый предмет).
    fn take_kit(&mut self, body: usize, _cell: usize) -> bool {
        self.ai_pick_up_ground(body, crate::logic::carried::class::MEDIKIT, false)
    }

    /// спавн-клетка тела — дом `thinkReturn2Base`
    /// ([`PopulationPlacement::spawn_hex`], записан при размещении).
    fn spawn_hex(&self, body: usize) -> Option<usize> {
        self.try_body(body).map(|placement| placement.spawn_hex)
    }

    /// `sub_5B59A0(body, &cell)` — клетка ближайшего лежащего предмета
    /// классов 1|2|4 ([`Self::ai_nearest_ground_hex`], без ограничения радиуса).
    fn weapon_site(&mut self, body: usize) -> Option<usize> {
        let Some(placement) = self.try_body(body) else {
            return None;
        };
        self.ai_nearest_ground_hex(placement, ai::GROUND_CLASS_WEAPONISH)
    }

    /// `sub_5B8460(&cell, &comparator)` — хвост WeaponTake на клетке.
    fn take_weapon_at(&mut self, body: usize, cell: usize) -> bool {
        self.ai_take_weapon_at(body, cell)
    }

    /// Хвост `thinkThingTake` на точке сбора — тройня подбора и
    /// нормализация стволов ([`Self::ai_take_things_at`]).
    fn take_things_at(&mut self, body: usize, cell: usize) -> bool {
        self.ai_take_things_at(body, cell)
    }

    /// `sub_5B4490(healer, patient)` в обрамлении `sub_5A0BB0`
    /// ([`Self::ai_cure_ally`]).
    fn cure_ally(&mut self, body: usize, patient: usize) -> bool {
        self.ai_cure_ally(body, patient)
    }

    /// Планарная дистанция между телами (`sub_5B59FAD0`).
    fn bodies_distance(&self, a: usize, b: usize) -> Option<f32> {
        let me = self.try_body(a)?.position;
        let him = self.try_body(b)?.position;
        Some(ai_node::plane_distance([me[0], me[1]], [him[0], him[1]]))
    }

    /// Курс расстановки ([`PopulationPlacement::spawn_facing_degrees`]).
    fn spawn_facing(&self, body: usize) -> Option<f32> {
        self.try_body(body)
            .map(|placement| placement.spawn_facing_degrees.to_radians())
    }

    /// `sub_5AE170(entity, heading, 0x87)` — та же дверь поворота, что у
    /// прицельного доворота ([`Self::queue_rotation`] с [`activity::MASK_ROTATE_AIM`]).
    fn turn_to_heading(&mut self, body: usize, heading: f32) -> bool {
        self.queue_rotation(body, heading, activity::MASK_ROTATE_AIM)
    }

    /// Центр `sub_5A5730` — клетка обстрела штурмового класса
    /// ([`Self::ai_firing_cell`]; победитель пишется вызывающим в chase-паря узла).
    fn firing_cell(&mut self, body: usize, target: usize) -> Option<usize> {
        self.ai_firing_cell(body, target)
    }

    /// `sub_5B85B0` — самолечение раненого узла
    /// ([`Self::ai_self_heal`]; верх thinkBase/thinkPatrol).
    fn self_heal(&mut self, body: usize) -> bool {
        self.ai_self_heal(body)
    }

    fn flee(&mut self, body: usize, from: usize) -> bool {
        let Some((_hex, path)) = self.ai_route_away_from(body, from) else {
            return false;
        };
        self.start_ai_move(body, &path)
    }

    fn body_hex(&self, body: usize) -> Option<usize> {
        self.try_body(body).map(|placement| placement.hex)
    }

    fn patrol_draw(&mut self, body: usize) -> Option<usize> {
        self.ai_patrol_draw(body)
    }

    // -- M12 (P1-12): `CivilianNode`'s own seams -----------------------------------------------

    fn roll_int(&mut self, n: u32) -> u32 {
        self.rng.next_below(n)
    }

    fn roll_real(&mut self) -> f32 {
        self.rng.next_f32()
    }

    fn civilian_point(&mut self, body: usize) -> Option<crate::logic::checkpoints::CheckPoint> {
        GameScene::civilian_point(self, body)
    }

    fn civilian_next_point(&mut self, body: usize) {
        GameScene::civilian_next_point(self, body);
    }

    /// `sub_5AE170(body, facing, 3)` -- mask `3`, so bit `0` is set and the turn IS billed, unlike
    /// the sweep's `0x187`.
    fn civilian_turn(&mut self, body: usize, facing: f32) -> bool {
        self.queue_rotation(body, facing, activity::MASK_ROTATE_CIVILIAN)
    }

    /// ⚠️ **A port DECISION, recorded in `oracle/KNOWN_DIVERGENCES.md`.** The engine reads
    /// `(*(vtbl + 12))(character)` and uses the answer both as a `>= 2` gate and as a distance in
    /// CELLS; the move-range budget in hexes is the only scalar of this port that reads sensibly as
    /// both. Nothing proves they are the same number.
    fn civilian_range(&self, body: usize) -> i32 {
        i32::try_from(self.body_budget_hexes(body)).unwrap_or(i32::MAX)
    }

    /// ⚠️ The same decision for `sub_5B23E0(sub_516680(character))`, which is a DIFFERENT accessor
    /// on a different object and is compared against `3`. Also in `KNOWN_DIVERGENCES.md`.
    fn civilian_wander_budget(&self, body: usize) -> i32 {
        i32::try_from(self.body_budget_hexes(body)).unwrap_or(i32::MAX)
    }

    /// `sub_597BA0` -- "is there a type-8 (mode 1) item to be had".
    ///
    /// **Always `false` here, and that is a missing subsystem rather than a reading**: nothing in
    /// this port can find, reach or pick up a dropped item (`Inputs::weapon_site_known` is
    /// permanently false for the same reason). The consequence is visible and worth naming: a
    /// civilian that gets shot ALWAYS raises its alarm flag, so it always runs (state `4`) on the
    /// tick after the hit instead of ever taking the "grab that weapon and shoot back" branch
    /// straight away.
    fn civilian_weapon_nearby(&self, _body: usize) -> bool {
        false
    }

    /// `sub_516A10(character, 1)` **with a non-empty stack** -- a weapon that can actually fire.
    ///
    /// ⚠️ **Narrowed at P1-17, and the narrowing is what makes the reload branch reachable.** While
    /// this answered the wider "is there a weapon in the hands at all"
    /// ([`Self::civilian_has_weapon`]'s question) it was never `true` and `false` at the same time
    /// as its sibling, so `CivilianNode`'s "I have a gun but it is empty -> reload" arm could not be
    /// entered by any body. The pair now asks the two different questions the node asks:
    /// [`carried::armed_slot`] reports the rounds, and an empty magazine reads as unloaded.
    fn civilian_loaded_weapon(&self, body: usize) -> bool {
        self.try_body(body)
            .and_then(|placement| Self::active_weapon_slot_of(placement, &self.item_tables))
            .is_some_and(|(_slot, rounds)| rounds.is_some_and(|rounds| rounds > 0))
    }

    /// `sub_516A10(character, 1)` alone -- a weapon in the hands, loaded or not.
    fn civilian_has_weapon(&self, body: usize) -> bool {
        self.try_body(body)
            .is_some_and(|placement| Self::body_weapon(placement, &self.item_tables).is_some())
    }

    /// `sub_599EA0`'s own-container reload -- the same [`Self::reload_body`] the player's own key
    /// reaches, so a civilian is priced (`mp2reload`) and refused (`sub_566AD0`) exactly as a
    /// player body is.
    fn civilian_reload(&mut self, body: usize) -> bool {
        self.reload_body(body).is_some()
    }

    /// `sub_545F70(entity->graphHuman(), 1 | 2)` -- a frightened civilian runs, and stops running
    /// when the fright wears off.
    ///
    /// The same [`Self::set_gait`] the posture buttons call, so the gait change reprices
    /// `mp_per_hex` and drops the move-range overlay exactly as a player's does.
    fn civilian_set_gait(&mut self, body: usize, gait: movepoints::Gait) {
        GameScene::set_gait(self, body, gait);
    }

    fn civilian_hostile(&self, body: usize, factions: u32) -> Option<usize> {
        self.civilian_hostile_in_sight(body, factions)
    }

    fn civilian_away_from(&self, body: usize, target: usize) -> Option<[f32; 3]> {
        let me = self.try_body(body)?.position;
        let him = self.try_body(target)?.position;
        Some([me[0] - him[0], me[1] - him[1], me[2] - him[2]])
    }

    fn civilian_flee_cell(&self, body: usize, away: [f32; 3], range: i32) -> Option<usize> {
        self.civilian_projected_cell(body, away, range)
    }

    fn civilian_cell_offset(&self, body: usize, dx: i32, dy: i32) -> Option<usize> {
        self.civilian_offset_cell(body, dx, dy)
    }

    /// `sub_5B59A0` -- the nearest object of type `7`.
    ///
    /// **Always `None`**: this port has no index of the engine's typed level objects, so the 40%
    /// branch of state `8` can never be taken and every civilian falls through to its route point.
    /// Recorded in `oracle/KNOWN_DIVERGENCES.md` rather than approximated with some other object
    /// list, which would put civilians in places the engine never sends them.
    fn civilian_interest_cell(&mut self, _body: usize) -> Option<usize> {
        None
    }

    fn take_civilian_hit(&mut self, body: usize) -> Option<ai_node::CivilianAttacker> {
        self.try_body_mut(body)?.civilian_hit.take()
    }

    fn patrol_walk(&mut self, body: usize, target: usize) -> bool {
        let Some(path) = self.ai_patrol_path(body, target) else {
            return false;
        };
        self.start_ai_move(body, &path)
    }

    // -- M12 (P1-14): the BOT seams ------------------------------------------------------------

    /// `sub_5B4CB0(myId, &out, 256)` / `sub_5B4E00(..., zone)`.
    ///
    /// Аудит §7.3: фильтр — ВИД
    /// ЧЕЛОВЕК, `sub_516AC0(entity) & 256` ([`registry::EntityWord::kind`] & [`registry::KIND_PEOPLE`]),
    /// а НЕ враждебность. Прежняя подстановка [`Self::hostile_between`] опровергнута дочитанным
    /// дизассемблером: боевой фильтр с отношением живёт в ОТДЕЛЬНОМ `sub_5B4950` (там же и
    /// проверка атакуемости техники), сервисный — читает только вид. Видимый мирный человек —
    /// допустимая цель (рекламный бот ходит за прохожим), видимая техника (`0x200`) маску не
    /// проходит. KDR-51 про свободную подходную клетку остаётся в силе — поправлен был
    /// [`Self::bot_approach_cell`], а не этот фильтр.
    ///
    /// The ZONE half of `sub_5B4E00` IS reproduced: a trading bot's candidate must additionally
    /// stand on one of its own cells (`sub_5B5C70`).
    fn bot_visible_targets(&mut self, body: usize, zone: Option<ai_bot::BotZone>) -> Vec<usize> {
        let cells = zone.map(|zone| self.bot_zone_cells(zone));
        self.visible_bodies_matching(body, |other| {
            if self.is_gone(other) {
                return false;
            }
            // `sub_516AC0(entity) & 256` — буквально: бит вида «человек», составные виды
            // (`0x300` и прочие сочетания) бит не теряют.
            let is_human = self
                .entities
                .entry(other)
                .is_some_and(|entry| entry.word().kind() & registry::KIND_PEOPLE != 0);
            if !is_human {
                return false;
            }
            match (&cells, self.body_hex(other)) {
                (None, _) => true,
                (Some(cells), Some(hex)) => cells.contains(&hex),
                (Some(_), None) => false,
            }
        })
        .unwrap_or_default()
    }

    /// `sub_55C270(entity, 0, &out, 4)`, intersected with the zone when the class has one.
    ///
    /// The flood is [`Self::ai_patrol_draw`]'s own -- `PassField` bounded by the body's move
    /// points, which is what `MPLimitDrv` makes of the engine's mode `4`. The intersection is
    /// [`crate::logic::ai_node::keep_reachable`] (`sub_5B54F0`) run the other way round: the
    /// engine filters the zone by the flood, this filters the flood by the zone, and the set is
    /// the same one.
    fn bot_reachable_cells(&mut self, body: usize, zone: Option<ai_bot::BotZone>) -> Vec<usize> {
        let Some(here) = self.body_hex(body) else {
            return Vec::new();
        };
        let budget = self.body_budget_hexes(body);
        if budget == 0 {
            return Vec::new();
        }
        let Some(sealed) = self.sealed_grid.as_ref() else {
            return Vec::new();
        };
        let occupancy = self.occupancy_by_hex();
        let field = PassField::compute(sealed, here, occupant_lookup(&occupancy));
        let reachable: Vec<usize> = field.reachable(budget).filter(|&hex| hex != here).collect();
        let Some(zone) = zone else {
            return reachable;
        };
        let cells = self.bot_zone_cells(zone);
        reachable
            .into_iter()
            .filter(|hex| cells.contains(hex))
            .collect()
    }

    fn bot_can_see(&self, body: usize, target: usize) -> bool {
        !self.is_gone(target) && self.sees_any_matching(body, |other| other == target)
    }

    fn bot_target_in_zone(&self, body: usize, target: usize, zone: ai_bot::BotZone) -> bool {
        let _ = body;
        self.body_hex(target)
            .is_some_and(|hex| self.bot_zone_cells(zone).contains(&hex))
    }

    /// `sub_55CC20(target)` + `sub_55CAA0(target)` -- where to walk in order to reach
    /// a target: the APPROACH CELL, not the target's own cell.
    ///
    /// The engine's answer lives in `dword_70FFD0` -- the "what did the wave hit" table the
    /// flood's own callbacks write: per
    /// occupant, `[0]` the cheapest wave distance of bumping into it, `[1]/[2]` the FREE frontier
    /// cell the wave backed off from (`[ДИЗ 0x55AD0B/0x55AD12]`: `sub_55AC80` stores its
    /// `a2`/`a3`, the EXPANDING hex). `thinkAttack` floods in mode 5 (`0x59b03b push 5`) and reads
    /// the target's record back; `rec[0] == -1` is the engine's «к цели нельзя подойти» gate
    /// (`sub_55CC20`, `0x6956B0`).
    ///
    /// This port does not need to build that table beside the wave, because the wave ALREADY
    /// builds it: [`crate::logic::path::PassField`]'s blocker map is the same record set, written
    /// by the same min-rule (`nd < existing.cost`), with [`crate::logic::path::Blocker::from`] the
    /// same free frontier hex. The per-flood reset (`sub_55A080`'s preamble, all 256 triples =
    /// −1) is a fresh [`PassField::compute`] here. So the whole seam is: flood from the bot's own
    /// cell over the live occupancy, read the target's record, answer the recorded cell -- and
    /// `None` when the wave never met the body (an unreachable/"island" target among them), which
    /// parks the node in its rest state exactly like the engine's own empty answer.
    fn bot_approach_cell(&mut self, body: usize, target: usize) -> Option<usize> {
        if self.is_gone(body) || self.is_gone(target) {
            return None;
        }
        let here = self.body_hex(body)?;
        let sealed = self.sealed_grid.as_ref()?;
        // Волна погони (`sub_55A080`, mode 5): занятые клетки блокируют и ПИШУТСЯ в таблицу
        // подходов. Хвост «давить врагов» `sub_55C3F0` здесь не при чём — он ветки ТЕХНИКИ, а
        // боты пешие (портаводской механизм [`Self::walker_occupancy`] остаётся при своих
        // вызывающих).
        let occupancy = self.occupancy_by_hex();
        let field = PassField::compute(sealed, here, occupant_lookup(&occupancy));
        let id = u32::try_from(target).ok()?;
        field.blocker(id).map(|blocker| blocker.from)
    }

    /// `sub_5B71F0(myId, &(mine + (1, 1, 1)), &activity, &error)` -- the repair bot's "repair".
    ///
    /// **P1-18: this fires now.** It used to answer `false` unconditionally, on the reading that a
    /// shot needs a target body; reading `sub_5B71F0` on the bytes showed the opposite -- it has no
    /// target at all, because the descriptor it builds names the SHOOTER
    /// (`0x5b72f0 push esi`, and `esi` is `[ebp+8]`). [`Self::shoot_at_point`] is that factory, and
    /// what a repair bot does is stand over its work firing its own `hcyber` into its feet for
    /// three turns.
    ///
    /// The point is `sub_59B200`'s: the bot's own world position plus `1.0f` on each of the three
    /// axes. **The constant is bytes, not the decompiler** -- `0x59b328 movss xmm0, [0x68210c]` and
    /// the four bytes there are `00 00 80 3f`.
    fn bot_repair_shot(&mut self, body: usize) -> bool {
        let Some(position) = self.try_body(body).map(|placement| placement.position) else {
            return false;
        };
        self.shoot_at_point(
            body,
            [position[0] + 1.0, position[1] + 1.0, position[2] + 1.0],
        )
    }

    /// **`N2.3`: шов автобуса заполнен настоящей высадкой** — [`Self::drop_all_passengers`],
    /// то есть `sub_598770` целиком.
    ///
    /// ⛔ **Боевого вызывающего у высадки НЕТ, и говорить обратное нельзя.** Состояние `2`
    /// (`BusState::DropPassengers`) достижимо только через маршрут, а маршрутов в 1.64 нет —
    /// `crate::logic::ai_bus`, док модуля: резолв имени маршрута `0x41E330` это
    /// `xor eax,eax; ret 4` целиком. ⇒ шов заполнен верно, но остановка автобуса недостижима — и
    /// у оригинала тоже. Прежняя запись здесь называла живыми вызывающими
    /// [`Self::retire_crew_of`] и [`Self::forget_body_number`]; **ни один из них высадку не
    /// зовёт** — они делают своё, а фраза прятала как раз то, что вызывающего нет.
    fn bus_drop_passengers(&mut self, body: usize) -> bool {
        self.drop_all_passengers(body)
    }

    /// `sub_598390`'s home cell: where the trading bot was placed.
    ///
    /// The engine reads it out of the save stream; this port has none, so the placement's own hex
    /// is used. They are the same cell on a level that has just been loaded, which is every level
    /// this port can produce.
    fn bot_home_cell(&self, body: usize) -> Option<usize> {
        self.try_body(body).map(|placement| placement.hex)
    }

    // -- M12 (P1-14): the ALARMIST seam ---------------------------------------------------------

    /// `*(byte)(entity->slot5() + 36) = 1` -- force this body's panic selector to `shock`.
    ///
    /// The write and the read are two halves of one mechanism that this port had separately and
    /// could not connect: [`crate::logic::panic::PanicSelector::evaluate`] has taken a
    /// `forced_shock` flag since M7.3 with the note "a body field this port has no equivalent
    /// for", and `sub_59C6C0` is its only writer in the whole engine. See
    /// [`crate::logic::ai_civil`].
    ///
    /// Applied by evaluating the selector immediately, because that is what the engine's own
    /// branch does -- `sub_5834E0` answers `shock` from the flag WITHOUT touching the generator,
    /// so there is no roll to defer.
    fn force_shock(&mut self, body: usize) {
        let table = std::mem::take(&mut self.panic_table);
        // Заимствование по частям ([`Self::body_of_mut`]): у тела правится паника, а бросок идёт
        // из общего генератора сцены.
        let Self { entities, rng, .. } = self;
        if let Some(placement) = Self::body_of_mut(entities, body) {
            // Флаг `+36` ставится НА СЕЛЕКТОРЕ и живёт до первого чтения
            // (`sub_5834E0`'s opening branch). Немедленная оценка ниже отвечает Shock по флагу,
            // НЕ съедая его, — флаг переживёт её и будет consumed ближайшей оценкой начала хода
            // ([`Self::refresh_panic`]), так что шок алярмиста держится до его следующего хода.
            placement.panic.force_shock();
            let morale = placement.morale.unwrap_or(0);
            let before = placement.panic.state();
            let after = placement.panic.evaluate(&table, morale, true, false, rng);
            if before != after {
                eprintln!(
                    "kdr level {}: alarmist body {body}: {before:?} -> {after:?} (forced)",
                    self.level_name
                );
            }
        }
        self.panic_table = table;
    }

    /// ≙ первая половина `sub_5AD060` (`sub_5AD200`): оценить селектор паники тела —
    /// мораль против `panic.txt`, флаг `+36` съедается первым — и вернуть состояние, которым
    /// синглтон парковал тело. Единственный вызывающий — `AiSide::panic_gate` на ПЕРВОМ кадре
    /// хода узла: оригинал оценивает панику ТОЛЬКО там (решение владельца 2026-09-09 сняло
    /// портовую вторую дверь «по попаданию»).
    ///
    /// Побочный эффект — строка в ленту сообщений (`sub_550B40`): состоянию с поведением отвечает
    /// ключ `aiu_*_panic`, формат `%s` = отображаемое имя бойца (`sub_52B5B0`). Строка пишется
    /// телу ЛЮБОЙ стороны — гейта «своё/чужое» у `sub_550B40` нет. Никакого экрана этот путь не
    /// открывает: в поставке КДР `PanicScreen.txt` отсутствует, а `sub_550B40` пишет только
    /// строку (слово владельца: «просто в игровом логе справа внизу пишется»).
    ///
    /// `None` — «тела нет / морали нет / таблицы нет», вызывающий читает его как `Normal`.
    fn refresh_panic(&mut self, body: usize) -> Option<panic::PanicState> {
        if self.panic_table.is_empty() {
            return None;
        }
        let table = std::mem::take(&mut self.panic_table);
        // Заимствование по частям — как у `force_shock` выше: селектор правится у тела, бросок
        // идёт из общего генератора, строка — из str_res в общую ленту сообщений.
        let Self {
            entities,
            rng,
            strings,
            messages,
            ..
        } = self;
        let placement = Self::body_of_mut(entities, body)?;
        let morale = placement.morale?;
        let forced = placement.panic.take_forced_shock();
        let before = placement.panic.state();
        let state = placement.panic.evaluate(&table, morale, forced, false, rng);
        if state != before {
            eprintln!(
                "body {body} ({}) morale {morale}: {before:?} -> {state:?}",
                placement.sys_name
            );
        }
        // `sub_550B40`: ключ по состоянию; у `normal` поведения нет — сообщений не бывает вовсе.
        if panic::PanicPlayer::has_behaviour(state) {
            let key = match state {
                panic::PanicState::Shock => panic::LOG_KEY_SHOCK,
                panic::PanicState::Panic => panic::LOG_KEY_PANIC,
                panic::PanicState::Berserk => panic::LOG_KEY_BERSERK,
                panic::PanicState::Normal => unreachable!("has_behaviour отсеял"),
            };
            let line = crate::logic::str_res::format1(strings.get(key), &placement.display_name);
            messages.push(line);
        }
        self.panic_table = table;
        Some(state)
    }

    fn turn_toward(&mut self, body: usize, target: usize) -> bool {
        self.start_ai_turn(body, target)
    }

    fn sweep_turn(&mut self, body: usize, leg: u32) -> bool {
        self.start_sweep_leg(body, leg)
    }

    /// M11: `sub_596A40(group, self, 0, &target, range)` -- the broadcast that raises
    /// `enemy_reported` on the allies who did not see the enemy themselves.
    ///
    /// PROVED BY DISASSEMBLER for the radius (`0x5a67da  movss xmm0, [0x697c3c]`; `0x697c3c` holds
    /// `00 00 b0 41` = `22.0f`) and for the shape: `sub_596A40` walks the group's node list, skips
    /// the caller, computes a 3-D distance between the two bodies' world points and calls slot
    /// `+36` on every one within the radius.
    ///
    /// Радиус — аргумент класса-отправителя, не константа сцены:
    /// [`ai_node::AI_ALERT_RANGE_ASSAULT`] (22.0) у штурмовика/патруля,
    /// [`ai_node::AI_ALERT_RANGE_FIXED`] (34.0, `0x697c20`, `00 00 08 42`) у гвардии.
    ///
    /// The receiver, `sub_5A5460`, keeps the CLOSEST report -- reproduced below.
    fn alert_allies(&mut self, body: usize, target: usize, range: f32) {
        let Some((origin, side)) = self
            .try_body(body)
            .map(|placement| (placement.position, turn::side_of_team(&placement.team)))
        else {
            return;
        };
        let Some(enemy_hex) = self.body_hex(target) else {
            return;
        };
        let Some(enemy_pos) = self.try_body(target).map(|placement| placement.position) else {
            return;
        };
        // Decided first, written afterwards: the "closest report wins" test reads the grid, and the
        // write borrows the placements mutably.
        let mut told: Vec<usize> = Vec::new();
        for (index, placement) in self.bodies() {
            if index == body {
                continue;
            }
            if turn::side_of_team(&placement.team) != side {
                continue;
            }
            if placement.is_gone() {
                continue;
            }
            let listener = placement.position;
            if distance3(listener, origin) > range {
                continue;
            }
            // `sub_5A5460`: with a report already stored, the new one wins only if its cell is
            // nearer to the LISTENER than the stored cell is.
            let replace = match placement.reported_enemy_at {
                None => true,
                Some(stored) => match self.hex_world_point(stored) {
                    Some(stored_point) => {
                        distance3(listener, enemy_pos) < distance3(listener, stored_point)
                    }
                    // A stored cell that no longer resolves is worse than any live report.
                    None => true,
                },
            };
            if replace {
                told.push(index);
            }
        }
        for index in told {
            self.body_mut(index).reported_enemy_at = Some(enemy_hex);
            // хвост: вместе с клеткой пишется и репортёр (у оригинала это само поле
            // `+48` узла — непустой номер и «ждёт», и «кто принёс», `sub_5A5460`).
            self.body_mut(index).reported_enemy_reporter = Some(body);
        }
    }

    /// M11: the tail of `sub_5A5230` (`ShotAt`) and `sub_5A5000` (`Reported`) -- hand the node the
    /// cell to chase and clear the flag that offered it (`*(this+68) = 0` / `*(this+12) = 0`), so
    /// one shot cannot start the same chase on every later turn.
    fn take_pursuit_trigger(
        &mut self,
        body: usize,
        which: ai_node::PursuitTrigger,
    ) -> Option<usize> {
        // хвост: движок берёт не саму клетку триггера, а случайную достижимую из
        // диска вокруг неё (`sub_5B47D0` радиуса 3/1 → `sub_5B54F0` → `sub_5B54A0`) —
        // [`Self::ai_scatter_pursuit_cell`]. Флаг снимается так же одноразово.
        let placement = self.try_body_mut(body)?;
        let cell = match which {
            ai_node::PursuitTrigger::ShotAt => placement.shot_at_from.take(),
            ai_node::PursuitTrigger::Reported => {
                // хвост: доклад уносит с собой и репортёра — поля синхронны.
                placement.reported_enemy_reporter = None;
                placement.reported_enemy_at.take()
            }
        }?;
        let radius = match which {
            ai_node::PursuitTrigger::ShotAt => ai_node::PURSUIT_SCATTER_SHOT_AT,
            ai_node::PursuitTrigger::Reported => ai_node::PURSUIT_SCATTER_REPORTED,
        };
        Some(self.ai_scatter_pursuit_cell(body, cell, radius))
    }

    /// M11: `sub_5A44A0`'s state gate. The engine never RAISES the shot-at flag while the node sits
    /// in state `2`, `3` or `4`; this port raises it on the body when damage lands and drops it here
    /// on the frames the engine would have refused.
    fn forget_being_shot_at(&mut self, body: usize) {
        if let Some(placement) = self.try_body_mut(body) {
            placement.shot_at_from = None;
        }
    }

    /// хвост: «выбыла ли эта сущность» — опрос-замена события 3 (`sub_518BC0`
    /// рассылает смерть `{жертва, убийца, 0}` подписчикам кода 3, т.е. Patrol/Assault;
    /// см. доку шва в [`crate::logic::ai_turn::AiWorld`]). Тела нет в реестре — то же
    /// «выбыл»: узел всё равно не может продолжать держать его в поле.
    fn body_gone(&self, _body: usize, other: usize) -> bool {
        self.try_body(other)
            .is_none_or(|placement| placement.is_gone())
    }

    /// хвост: assault-половина события 3 (`sub_5A4650`) — репортёр доклада умер,
    /// доклад снят целиком (`+48 = 0`): «сообщили» больше не открывает погоню.
    fn forget_dead_report(&mut self, body: usize) {
        let dead = self
            .try_body(body)
            .and_then(|placement| placement.reported_enemy_reporter)
            .is_some_and(|reporter| self.body_gone(body, reporter));
        if dead {
            if let Some(placement) = self.try_body_mut(body) {
                placement.reported_enemy_reporter = None;
                placement.reported_enemy_at = None;
            }
        }
    }

    /// Одно замечание, остановившее ходьбу `body` — `[ДИЗ sub_5C0F20` →
    /// `sub_5AEB10(5, &enemy)]`. Снял — доставил: [`crate::logic::ai_turn::AiSide`] снимает телу
    /// «отходивший» и подаёт узлу `Interrupt::NewEnemy` (коды 4/5 → фаза 1, ход переснимается).
    fn take_walk_interrupt(&mut self, body: usize) -> Option<usize> {
        self.walk_sighting_interrupts.remove(&body)
    }

    /// (G5): погасить ОДНО событие «кончились мувпоинты» тела —
    /// см. [`Self::move_point_interruptions`].
    fn take_move_points_interrupt(&mut self, body: usize) -> bool {
        self.move_point_interruptions.remove(&body)
    }

    /// (G3): см. [`Self::activity_owner`] — владелец играющей активности.
    fn activity_owner(&self) -> Option<usize> {
        GameScene::activity_owner(self)
    }
}

/// M11: how far "я увидел врага!" carries -- `sub_596A40`'s own last argument.
///
/// PROVED BY DISASSEMBLER: `0x5a67da  movss xmm0, dword ptr [0x697c3c]`, and the four bytes at
/// `0x697c3c` are `00 00 b0 41` = `22.0f`. The same constant appears in `thinkLookRound` and
/// `thinkPursuit`, and it is the same one `sub_5A13D0` uses -- it is the group's alert range, not
/// anything to do with patrol radii.
///
/// Сцена больше не держит свою копию — радиус приезжает аргументом
/// [`AiWorld::alert_allies`] от класса-отправителя ([`ai_node::AI_ALERT_RANGE_ASSAULT`] здесь,
/// [`ai_node::AI_ALERT_RANGE_FIXED`] = 34.0 у гвардии). Алиас ТОЛЬКО для тестов
/// (в игровом коде читай `ai_node::AI_ALERT_RANGE_*` напрямую).
#[cfg(test)]
pub(in crate::level::scene) const ALERT_RADIUS: f32 = ai_node::AI_ALERT_RANGE_ASSAULT;

/// M11: how close a shot has to land for a body that was not its target to notice.
///
/// PROVED BY DISASSEMBLER: `sub_5A44A0` compares the distance against `[0x697c18]`
/// (`0x5a4511 movss xmm0, dword ptr [0x697c18]`, `0x5a451c comiss xmm0, xmm1`, `0x5a451f ja`), and
/// the four bytes at `0x697c18` are `00 00 a0 40` = `5.0f`. A body that WAS the target notices
/// whatever the distance.
pub(in crate::level::scene) const NEAR_MISS_RADIUS: f32 = 5.0;

/// Plain 3-D distance between two world points, which is what both radii above are measured in
/// (`sub_596A40` and `sub_5A44A0` each square three differences and take one `sqrt`).
pub(in crate::level::scene) fn distance3(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}
