//! Реализация `AiWorld` для `GameScene`.

use crate::level::scene::ai_bridge::ApproachPlan;
use crate::level::scene::*;

/// Сцена ТАК, как её видит ИИ — мир, которым думает дерево поведения компьютерной стороны. Всё здесь — чтение или действие, которое у сцены уже было; трейт нужен, чтобы [`crate::logic::ai_turn`] тестировался таблицей чисел, а не уровнем, и чтобы у ИИ не выросли собственные правила стрельбы и ходьбы.
impl AiWorld for GameScene {
    fn in_combat(&self) -> bool {
        self.world.combat.current
    }

    /// Каждое живое тело стороны в порядке обхода; мёртвому нечего отыгрывать.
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
        // Орудие машины — её строка `tech.txt`, а не что-то в руках.
        let has_usable_weapon = Self::body_weapon(placement, &self.level.item_tables).is_some();
        // Одна видимость врагов на тело за вызов: общая у цели и у «подойдем поближе» (трасса окклюзии — самая дорогая часть).
        let visible = self.ai_visible_hostiles(body);
        let own_target = visible
            .clone()
            .and_then(|visible| self.ai_nearest_of(body, visible));
        // `sub_5B4AC0` — набор видимых врагов ГРУППЫ, спрашивается в порядке веток `thinkBase` (только когда собственный набор пуст) и при попадании кормит тело целью: набор — номера сущностей, `FixedEnemyNode::thinkBase` берёт один как любого врага (диапазонный гейт `sub_5B6130`).
        // ПЕРВЫЙ номер — порядок обхода набора (`std::set`, по возрастанию); какого из них движок отдаёт телу, не читано — ОТСТУПЛЕНИЕ.
        // Доклад группы читают ТОЛЬКО стационарные классы: `callers sub_5B4AC0` = `sub_59CEB0`/`sub_59D950`/`sub_59E110` (`FixedEnemyNode`) и `sub_5A80B0`/`sub_5A86B0` (`|FT|`, `FixedTech`). Штурм (`sub_5A5B10`), патруль (`sub_5A00D0`/`sub_5A13D0`) и их машинные двойники берут цель только из своего зрения (`sub_5B4950`);
        // штурмовой `thinkAttack` без своей цели печатает «врагов нет - будем преследовать последнего» (`0x696B30`) и уходит в погоню, не стреляя. Цель группы у штурмовика на `redhot` давала поворот и выстрел сквозь стену в того, кого видел другой боец.
        let reads_group_report = matches!(
            placement.behaviour,
            ai_table::Behaviour::Fixed | ai_table::Behaviour::FixedTech
        );
        let group_target =
            if own_target.is_none() && reads_group_report && !placement.subteam.is_empty() {
                self.group_visible_hostiles(&placement.subteam)
                    .into_iter()
                    .next()
            } else {
                None
            };
        let target = own_target.or(group_target);
        // Волна проходимости и карта занятости — одни на тело за вызов: у «подойдем поближе» и у достижимости клетки цели входы те же.
        let needs_field = target.is_some()
            && placement.movement.is_some()
            && placement.current_mp.unwrap_or(0) > 0;
        let wave = needs_field
            .then(|| self.mover_wave(body, placement.hex))
            .flatten();
        ai_turn::Sensed {
            // busy — ПЕР-ТЕЛЬНЫЙ вопрос: `sub_5B8750` читает слот `+0x10` КОНКРЕТНОГО узла (BUSY-кадр у узла, чья активность играет, а не у всей стороны). Глобальный ответ (`activity_in_flight()`) морозил решения ВСЕХ тел из-за ходьбы одного; ходьба тела A держит курсор на A
            // ([`crate::logic::ai_turn::AiSide::tick`] через [`AiWorld::activity_owner`]). Ходьба, доворот и выстрел — три класса одного слота, `sub_5B8750` не различает, какой в нём ([`Self::activity_owner`]).
            // Не `player_input_locked`: тот спрашивает и чей ход, для ИИ всегда ложно и морозил бы каждую компьютерную сторону.
            previous_action_busy: self.activity_of_body(body),
            // Остаток ОД. См. предупреждение `ai_node::Inputs::can_act`: это подставляется за два разных вопроса оригинала.
            can_act: placement.current_mp.unwrap_or(0) > 0,
            // `sub_5B60F0` — «человек ли И сидит ли» (`GraphHuman+48 == 1`); у техники человека нет — всегда `false`, как у оригинала.
            is_sitting: !placement.is_vehicle && placement.stance.is_crouching(),
            has_usable_weapon,
            target,
            aimed_at_target: target.is_some_and(|target| self.ai_can_fire(body, target)),
            out_of_reach: target.is_some_and(|target| self.ai_out_of_reach(body, target)),
            // Шестиградусная проверка угла движка, отдельно от «могу ли стрелять» (`Sensed::turned_onto_target`). Тело без цели считается повёрнутым: поле не держит поворот открытым для тела, которому не во что целиться.
            turned_onto_target: target.is_none_or(|target| self.is_aimed_at(body, target)),
            // `route_to_target` — настоящая достижимость цели волной [`Self::ai_hex_reachable`] (PassField от тела), а не «есть движение и ОД»; флуд только для тел с целью и живым бюджетом.
            // «подойдем поближе» найдёт маршрут ([`Self::ai_approach_plan`]): единственный вопрос ветки прерывания `1` у ходячих классов. Волна — только для тел с целью и живым бюджетом.
            approach_route: wave.as_ref().is_some_and(|field| {
                self.ai_approach_has_route(body, field, visible.unwrap_or_default())
            }),
            route_to_target: wave.as_ref().is_some_and(|field| {
                target
                    .and_then(|target| self.body_hex(target))
                    .is_some_and(|hex| field.distance(hex).is_some())
            }),
            // `at_home` — «тело на своей спавн-клетке» (`thinkReturn2Base` `+44/+48`, пишет конструктор класса из клетки старта; у порта [`PopulationPlacement::spawn_hex`]). Константа `true` мгновенно сваливала `Return2Base` в `Base` — состояние не жило.
            at_home: placement.hex == placement.spawn_hex,
            // Пока ничего не происходит, ходят только два патрульных поведения `ai.txt`. `fixed` стоит на месте по имени, гражданские поведения (`randomNPC`, `indifferent`, `alarmist`, боты) — свои узлы, которых порт не моделирует вовсе.
            patrols: matches!(
                placement.behaviour,
                ai_table::Behaviour::Patrol | ai_table::Behaviour::PatrolTech
            ),
            // `assault`/`assaulttech` — ДРУГОЙ класс узла (`AssaultEnemyNode`, `sub_5A4560`), а не режим fixed-листа: девять состояний против шести, два триггера преследования, которых у fixed нет, и нигде нет «вернуться на пост».
            // Тяжелейшее боевое поведение поставки: 125 из 787 размещений по всем 31 картам, в 3.3 раза больше `fixed` (38).
            assault: matches!(
                placement.behaviour,
                ai_table::Behaviour::Assault | ai_table::Behaviour::AssaultTech
            ),
            // `assaulttech` — тот же узел, но свой attack-тело (`5AB170` против `5A5B10`): без гранатного гейта и без осанки по здоровью.
            assault_tech: placement.behaviour == ai_table::Behaviour::AssaultTech,
            // Два триггера преследования — флаги на узле у оригинала (`+68` и `+48`); у порта на теле ([`PopulationPlacement::shot_at_from`]).
            shot_at: placement.shot_at_from.is_some(),
            enemy_reported: placement.reported_enemy_at.is_some(),
            // Чей доклад несёт `target`, когда он от группы — вопрос группы вверху метода, `Sensed::group_spotted_enemy`.
            group_spotted_enemy: group_target.is_some(),
            // Швы по узлам полного дерева поведения. `next_target` заполняет `AiSide::tick` по списку игнора самого узла (разность `sub_5B7F10` движка); `shot_fired_nearby` — вопрос обработчика события `6`: выстрел лёг НА тело или в 5.0 от него (`shot_at_from` пишется ровно по этому тесту).
            next_target: None,
            shot_fired_nearby: placement.shot_at_from.is_some(),
            // `sub_5B8840(this+64)` — «нести меньше двух аптечек И есть лежащая на земле» (`sub_5B5740(body, 32) < 2 && sub_5B57C0(body, &cell, 32)`).
            // У техники вопроса нет: `sub_5B8840` зовут только `sub_59D950` (`FixedEnemyNode::thinkBase`) и `sub_5A6650` (`AssaultEnemyNode::thinkFixed`) — ни одного обработчика `PatrolTech`/`FixedTech`/`AssaultTech` среди вызывающих (граф вызовов корпуса). Дрон шёл за аптечкой и тратил ход.
            kit_site: if placement.is_vehicle {
                None
            } else {
                self.ai_kit_site(placement)
            },
            // `sub_5B59A0(body, &cell)` — ближайший лежащий предмет классов 1|2|4, без ограничения радиуса.
            weapon_site: self.ai_nearest_ground_hex(placement, ai::GROUND_CLASS_WEAPONISH),
            // Входы патрульного класса: граната/аптечка в запасе, раненый союзник, ближайший предмет классов 35 (`sub_5B57C0(me, 35)`).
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
            // Снова смотрим на курс расстановки? Порог как у доворота на цель — `dword_7088D0` = 6° ([`activity::AIM_EPSILON`]).
            at_spawn_heading: activity::is_turned_onto(
                placement.spawn_facing_degrees.to_radians(),
                placement.facing_degrees.to_radians(),
            ),
            // `thinkAttack` `+84/+88`: клетка, за которой гонится штурмовик, когда цель ушла; без неё погоне некуда идти.
            target_hex: target.and_then(|target| self.body_hex(target)),
            // `sub_5B6130` — ДИАПАЗОННАЯ половина, всё, что порт может ответить: то же число и та же плоская дистанция, по которым гейтятся четыре компаратора — страж, остающийся на месте, это тот, чья собственная клетка и так выиграла бы диапазонный тест своего компаратора.
            // Гранатная половина гейта дочитана ({СЕГ}): граната в руках мерит позицию дальностью БРОСКА (`dist <= max(throw-1, 1)`), а не ствола — `ai::ai_position_suitable`.
            target_in_weapon_range: target.is_some_and(|target| {
                self.try_body(target)
                    .is_some_and(|victim| self.ai_position_suitable(placement, victim))
            }),
            // Типы гражданской фабрики получают гражданские узлы: раньше им всем отдавали боевой лист, который видел «оружия нет», шёл в `thinkWeaponSearch` и застревал — девять тел на `h_house` не двигались весь бой.
            tech: placement.is_vehicle,
            civilian: match &placement.behaviour {
                ai_table::Behaviour::RandomNpc(spread) => {
                    Some(ai_turn::CivilianBehaviour::Wanders { spread: *spread })
                }
                ai_table::Behaviour::Indifferent => Some(ai_turn::CivilianBehaviour::Indifferent),
                // Пять классов, которые шли как `Still` (замена с оговоркой): теперь у них свои автоматы (`crate::logic::ai_bot`, `ai_bus`, `ai_civil`) — 43 размещения поставки.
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

    /// Охота state `9` мирного (`sub_599EA0`, else-ветка, {СЕГ}) — первый ДОСТИЖИМЫЙ лежащий ствол В РУКИ (`sub_516F50(container, 3, item)`). Скан — волна-A `sub_5B57C0` (ближайший по плоской дистанции), достижимость — `sub_527F80`, у порта PassField (`Self::ai_hex_reachable`). Цены ОД `sub_599EA0` не списывает.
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
        let sealed = self.world.sealed_grid.clone();
        let taken = self
            .objects
            .drops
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
        let Some(item) = self.objects.drops.take(entry) else {
            return false;
        };
        if let Some(live) = self.try_body_mut(body) {
            let _ = live
                .inventory
                .insert(crate::logic::death::Group::Hands, item.item);
        }
        true
    }

    /// Повторный вопрос по цели [`Sensed::aimed_at_target`](crate::logic::ai_turn::Sensed::aimed_at_target) — трейт-шов, который сцена оставляла на умолчании `false`: при пере-фокусе узла на другую видимую цель «прицелен» всегда отвечал «нет», и тело не стреляло вовсе. Ответ — `Self::ai_can_fire`, как у `sense`; линии огня в нём нет (см. его доку).
    fn aimed_at(&self, body: usize, target: usize) -> bool {
        self.ai_can_fire(body, target)
    }

    fn line_refused(&self, body: usize, target: usize) -> bool {
        self.ai_line_refused(body, target)
    }

    fn refused_shot_ends_turn(&self, body: usize, target: usize) -> bool {
        self.ai_refused_shot_ends_turn(body, target)
    }

    /// YOLO «Безоружная техника высаживает водителя» — [`Self::disarmed_machine_stands_down`].
    fn disarmed_machine_stands_down(&mut self, body: usize) -> bool {
        GameScene::disarmed_machine_stands_down(self, body)
    }

    /// Повторный вопрос по цели дальности машины — [`Self::ai_out_of_reach`], как у `sense`.
    fn out_of_reach(&self, body: usize, target: usize) -> bool {
        self.ai_out_of_reach(body, target)
    }

    /// Повторный вопрос по цели угла — та же проверка 6°, что в `sense` (`Self::is_aimed_at`); умолчание трейта (`true`) эта сцена отвечала бы нечестно.
    fn turned_onto(&self, body: usize, target: usize) -> bool {
        self.is_aimed_at(body, target)
    }

    fn fire(&mut self, body: usize, target: usize) -> bool {
        // Последний рубеж перед броском: граната в АКТИВНОМ предмете, которая этой цели ничего не
        // сделает, не бросается. Выбор гранаты уже отсекает такие пары
        // ([`crate::logic::ai_inv::switch_to_applicable_grenade`]), но отказ склада мог оставить
        // гранату активной — тогда `fire_between` бросил бы её впустую.
        let useless = self.try_body(body).and_then(|placement| {
            let slot = Self::throw_item_slot_of(placement)?;
            let grenade = placement
                .inventory
                .slot(slot)?
                .grenade(&self.level.item_tables)?;
            let victim = self.try_body(target)?;
            (!crate::logic::blast::grenade_affects(grenade, victim.is_vehicle, victim.resistances))
                .then(|| grenade.common.sys_name.clone())
        });
        if let Some(name) = useless {
            eprintln!(
                "kdrport level {}: body {body} will not throw «{name}» at #{target}: \
                 the blast cannot affect that body",
                self.level.name
            );
            return false;
        }
        // Подветка броска акта атаки ИИ `sub_5B6E20`: перед созданием `ThrowActivity` он спрашивает `sub_5B5E50` «безопасен ли бросок» ([`Self::throw_is_safe`]; у оригинала вызывающий один), подавая предмет, который уже достал. Отказ не бросает: `false`, машина листает остальные действия кадра.
        // Дверь ИИ нарочно, а не общий [`Self::fire_between`]: путь игрока (`sub_567EE0`) этой проверки не делает. Предмет без строки `grenades.txt` (камера/щит проходят ту же маску) вопроса не получает — радиуса у порта для него нет ([`Self::throw_is_safe`]).
        let item_range = self
            .try_body(body)
            .and_then(|placement| {
                Self::throw_item_slot_of(placement).and_then(|slot| placement.inventory.slot(slot))
            })
            .and_then(|item| item.grenade(&self.level.item_tables))
            .map(|grenade| grenade.range as f32);
        if let Some(item_range) = item_range {
            if let Some(aim) = self.body_aim_point(target) {
                if !self.throw_is_safe(body, item_range, aim) {
                    eprintln!(
                        "kdrport level {}: body {body} will not throw at {aim:?}: the blast would \
                         catch the group or a civilian",
                        self.level.name
                    );
                    return false;
                }
            }
        }
        // Бросок режима огня (`sub_5B6CA0`) — ДО этого шва, у вызывающего ([`Self::roll_fire_mode`]): гейт «хватит ли ОД» должен видеть уже брошенный режим.
        self.fire_between(body, target)
    }

    /// Гранатная ветка `thinkAttack` штурмовика (`5A5B10:375-381`, {HEXRAYS}):
    /// ```c
    /// v79 = sub_5B77E0(me, &AssaultWeaponComparator);   // штурмовое оружие — В РУКИ (побочка)
    /// if ( sub_5B7900(me)                                // граната есть → РУКИ НА ГРАНАТУ (побочка)
    ///      && ( v79 == 0                                 // штурмового оружия не нашлось
    ///           || sub_5B4310(me, target, враги) != 0 ) ) // или враги сбились в кучу
    ///     → вызывающий бросает (`sub_5B71A0`, он же путь выстрела)
    /// ```
    /// Обе половины гейта с побочками, поэтому шов меняет руки сам: на `true` граната УЖЕ в руках —
    /// следующий [`Self::fire`] бросает (`Self::throw_item_slot_of`). На провал тело повторяет
    /// `sub_5B77E0` (оружие в руки, граната в рюкзак) и отвечает `false` — вызывающий стреляет тем же
    /// кадром. `sub_5B7900 == 0` (гранат нет) — руки не тронуты, `false`.
    fn arm_grenade(&mut self, body: usize, target: usize) -> bool {
        self.ai_arm_grenade(body, target)
    }

    /// «подойдем поближе» ([`Self::ai_approach_plan`]): `target` в выборе не участвует — движок обходит весь набор видимых врагов, и цель в нём одна из.
    fn approach(&mut self, body: usize, _target: usize) -> bool {
        let path = match self.ai_approach_plan(body) {
            ApproachPlan::Nowhere => return false,
            ApproachPlan::Enemy(path) => path,
            ApproachPlan::Disc(mut routes) => {
                if routes.is_empty() {
                    return false;
                }
                // `sub_5B54A0` → `sub_510C20(n)`: жребий целочисленного потока по числу клеток диска.
                let n = u32::try_from(routes.len()).unwrap_or(u32::MAX);
                let pick = self.world.rng.next_below(n) as usize;
                routes.swap_remove(pick.min(routes.len() - 1))
            }
        };
        if path.is_empty() {
            return false;
        }
        self.start_ai_move(body, &path)
    }

    /// `sub_5B6D80` — «встать», да-ветка `sub_5B60F0` в `Fixed::thinkAttack` после исчерпания ignore-набора. Тот же [`Self::set_stance`], что у кнопки позы: SimpleStand, цена по `unit_inv`, отказ при нехватке ОД. `true` — стойка сменилась.
    fn stand_up(&mut self, body: usize) -> bool {
        self.ai_set_human_stance(body, movepoints::Stance::SimpleStand)
    }

    /// `sub_5B6D30` — «сесть», если ещё не сидит. Тот же [`Self::set_stance`], что у кнопки позы и [`Self::stand_up`]: Crouch, цена по `unit_inv` (7 ОД), отказ при нехватке ОД/невозможности приседа (вид `can_crouch`, в скафандре не приседают — данные species).
    /// `true` — стойка сменилась; `false`, включая «уже сидел» (`changed = false`, как no-op обёртки движка).
    fn sit_down(&mut self, body: usize) -> bool {
        self.ai_set_human_stance(body, movepoints::Stance::Crouch)
    }

    /// Осанка штурмовика по здоровью (`sub_5A5B10`, `{ДИЗ 0x5A627F}`): `sub_510BE0` — доля здоровья 0..1 (`current/max`); `>= 0.6` → `sub_5B6D80` (встать), иначе `sub_5B6D30` (сесть). Обе обёртки сами гейтят «уже в нужной стойке» ([`Self::set_stance`] отвечает `changed = false`): повторный вызов на каждом прицелившемся проходе бесплатен.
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
        self.ai_set_human_stance(body, requested)
    }

    fn reposition(&mut self, body: usize, target: usize, kind: ai_node::HexComparatorKind) -> bool {
        let Some(path) = self.ai_reposition_route(body, target, kind) else {
            return false;
        };
        self.start_ai_move(body, &path)
    }

    /// `sub_5B77E0` — лучший ствол склада в руки (`Self::ai_equip_best_weapon`).
    fn equip_best_weapon(
        &mut self,
        body: usize,
        comparator: crate::logic::ai_inv::WeaponComparator,
    ) -> Option<bool> {
        self.ai_equip_best_weapon(body, comparator)
    }

    /// `sub_5B7900` — граната в руки (`Self::ai_switch_to_grenade`).
    fn switch_to_grenade(&mut self, body: usize, target: Option<usize>) -> Option<bool> {
        self.ai_switch_to_grenade(body, target)
    }

    /// `sub_5B6CA0(me, a2, a3)` — ОДИН бросок общего генератора (`sub_510BE0`) перекатывает режим огня перед выстрелом (`sub_489F90` пишет `GraphHuman+84`, `sub_5B71A0` строит выстрел уже в нём). Пороги — константы вызовов (`sub_59CEB0`: 80/15, `sub_5A00D0`: 5/10, `sub_5A5B10`: 30/15), техника режим не перекатывает.
    /// Бросок только у СТВОЛЬНОЙ ветки: граната идёт мимо (`sub_5B71A0` без `sub_5B6CA0`). Побочный эффект как у оригинала — поле тела меняется, следующий выстрел катит заново.
    fn roll_fire_mode(&mut self, body: usize) -> bool {
        let band = match self.try_body(body).map(|placement| &placement.behaviour) {
            Some(ai_table::Behaviour::Fixed) => Some(accuracy::AI_FIRE_BAND_FIXED),
            Some(ai_table::Behaviour::Patrol) => Some(accuracy::AI_FIRE_BAND_PATROL),
            Some(ai_table::Behaviour::Assault) => Some(accuracy::AI_FIRE_BAND_ASSAULT),
            _ => None,
        };
        let Some(band) = band else {
            return false;
        };
        let mode = accuracy::rolled_fire_mode(self.world.rng.next_f32(), band);
        match self.try_body_mut(body) {
            Some(placement) if placement.fire_mode != mode => {
                placement.fire_mode = mode;
                true
            }
            _ => false,
        }
    }

    /// Непустой ли маршрут погони — та же волна, что у [`Self::ai_hex_reachable`].
    fn hex_reachable(&self, body: usize, hex: usize) -> bool {
        self.ai_hex_reachable(body, hex)
    }

    /// Гейт `thinkPursuit` патруля: курс на клетку против курса тела, 6° ([`activity::is_turned_onto`]).
    fn faces_hex(&self, body: usize, hex: usize) -> bool {
        self.ai_facing_to_hex(body, hex).is_none_or(|wanted| {
            self.try_body(body).is_none_or(|placement| {
                activity::is_turned_onto(wanted, placement.facing_degrees.to_radians())
            })
        })
    }

    /// `sub_5B81F0(курс, 0x87)` к клетке — тот же `RotateActivity`, что доворот на цель.
    fn turn_toward_hex(&mut self, body: usize, hex: usize, last_enemy: Option<usize>) -> bool {
        let Some(wanted) = self.ai_facing_to_hex(body, hex) else {
            return false;
        };
        let last_enemy = last_enemy.filter(|&target| {
            self.try_body(target).is_some()
                && !self.is_gone(target)
                && self.hostile_between(body, target)
        });
        self.queue_rotation_with_target(body, wanted, activity::MASK_ROTATE_AIM, last_enemy)
    }

    /// `sub_5B64B0` — подбор аптечек в радиусе 1.5 на клетке прибытия (`Self::ai_pick_up_ground`, маска 32, в РЮКЗАК с ценой ОД за предмет).
    fn take_kit(&mut self, body: usize, _cell: usize) -> bool {
        self.ai_pick_up_ground(body, crate::logic::carried::class::MEDIKIT, false)
    }

    /// Спавн-клетка тела — дом `thinkReturn2Base` ([`PopulationPlacement::spawn_hex`](crate::logic::placement::PopulationPlacement::spawn_hex), пишется при размещении).
    fn spawn_hex(&self, body: usize) -> Option<usize> {
        self.try_body(body).map(|placement| placement.spawn_hex)
    }

    /// `sub_5B59A0(body, &cell)` — клетка ближайшего лежащего предмета классов 1|2|4 (`Self::ai_nearest_ground_hex`, без ограничения радиуса).
    fn weapon_site(&mut self, body: usize) -> Option<usize> {
        let placement = self.try_body(body)?;
        self.ai_nearest_ground_hex(placement, ai::GROUND_CLASS_WEAPONISH)
    }

    /// `sub_5B8460(&cell, &comparator)` — хвост WeaponTake на клетке.
    fn take_weapon_at(&mut self, body: usize, cell: usize) -> bool {
        self.ai_take_weapon_at(body, cell)
    }

    /// Хвост `thinkThingTake` на точке сбора — тройня подбора и нормализация стволов (`Self::ai_take_things_at`).
    fn take_things_at(&mut self, body: usize, cell: usize) -> bool {
        self.ai_take_things_at(body, cell)
    }

    /// `sub_5B4490(healer, patient)` в обрамлении `sub_5A0BB0` (`Self::ai_cure_ally`).
    fn cure_ally(&mut self, body: usize, patient: usize) -> bool {
        self.ai_cure_ally(body, patient)
    }

    /// Плоская дистанция между телами (`sub_5B59FAD0`).
    fn bodies_distance(&self, a: usize, b: usize) -> Option<f32> {
        let me = self.try_body(a)?.position;
        let him = self.try_body(b)?.position;
        Some(ai_node::plane_distance([me[0], me[1]], [him[0], him[1]]))
    }

    /// Курс расстановки ([`PopulationPlacement::spawn_facing_degrees`](crate::logic::placement::PopulationPlacement::spawn_facing_degrees)).
    fn spawn_facing(&self, body: usize) -> Option<f32> {
        self.try_body(body)
            .map(|placement| placement.spawn_facing_degrees.to_radians())
    }

    /// `sub_5AE170(entity, heading, 0x87)` — та же дверь поворота, что у прицельного доворота (`Self::queue_rotation` с [`activity::MASK_ROTATE_AIM`]).
    fn turn_to_heading(&mut self, body: usize, heading: f32) -> bool {
        self.queue_rotation(body, heading, activity::MASK_ROTATE_AIM)
    }

    /// Центр `sub_5A5730` — клетка обстрела штурмового класса (`Self::ai_firing_cell`; победителя пишет вызывающий в chase-пару узла).
    fn firing_cell(&mut self, body: usize, target: usize) -> Option<usize> {
        self.ai_firing_cell(body, target)
    }

    /// `sub_5B85B0` — самолечение раненого узла (`Self::ai_self_heal`; верх thinkBase/thinkPatrol).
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
        self.ai_patrol_draw_keeping_field(body)
    }

    // Швы `CivilianNode`.

    fn roll_int(&mut self, n: u32) -> u32 {
        self.world.rng.next_below(n)
    }

    fn roll_real(&mut self) -> f32 {
        self.world.rng.next_f32()
    }

    fn civilian_point(&mut self, body: usize) -> Option<crate::logic::checkpoints::CheckPoint> {
        GameScene::civilian_point(self, body)
    }

    fn civilian_next_point(&mut self, body: usize) {
        GameScene::civilian_next_point(self, body);
    }

    /// `sub_5AE170(body, facing, 3)` — маска `3`: бит `0` взведён, поворот ПЛАТИТСЯ (в отличие от обзорного `0x187`).
    fn civilian_turn(&mut self, body: usize, facing: f32) -> bool {
        self.queue_rotation(body, facing, activity::MASK_ROTATE_CIVILIAN)
    }

    /// ⚠️ РЕШЕНИЕ ПОРТА (ОТСТУПЛЕНИЕ). Движок читает `(*(vtbl + 12))(character)` и берёт ответ и как гейт `>= 2`, и как дистанцию в КЛЕТКАХ; бюджет дальности хода в гексах — единственный скаляр порта, читающийся разумно в обоих смыслах. Что это одно число, ничем не доказано.
    fn civilian_range(&self, body: usize) -> i32 {
        i32::try_from(self.body_budget_hexes(body)).unwrap_or(i32::MAX)
    }

    /// ⚠️ То же решение для `sub_5B23E0(sub_516680(character))` — ДРУГОЙ акцессор другого объекта, сравнивается с `3`.
    fn civilian_wander_budget(&self, body: usize) -> i32 {
        i32::try_from(self.body_budget_hexes(body)).unwrap_or(i32::MAX)
    }

    /// `sub_597BA0` — «есть ли предмет типа 8 (режим 1) в доступности».
    /// ОТСТУПЛЕНИЕ: здесь всегда `false` — недостающая подсистема, не чтение: порт не находит, не достаёт и не подбирает выпавший предмет (`Inputs::weapon_site_known` постоянно false по той же причине). Следствие: гражданский под обстрелом ВСЕГДА поднимает флаг тревоги и на следующем такте бежит (состояние `4`), а не берёт ветку «схватить оружие и стрелять в ответ».
    fn civilian_weapon_nearby(&self, _body: usize) -> bool {
        false
    }

    /// `sub_516A10(character, 1)` **с непустым магазином** — оружие, которое реально выстрелит. Сужено: пока отвечало «есть ли в руках оружие вообще» ([`Self::civilian_has_weapon`]), не бывало `true` и `false` одновременно с соседом, и ветка «ствол есть, но пуст → перезарядка» `CivilianNode` не достигалась ни одним телом.
    /// Пара задаёт два разных вопроса узла: [`carried::armed_slot`] сообщает патроны, пустой магазин читается как незаряженный.
    fn civilian_loaded_weapon(&self, body: usize) -> bool {
        self.try_body(body)
            .and_then(|placement| Self::active_weapon_slot_of(placement, &self.level.item_tables))
            .is_some_and(|(_slot, rounds)| rounds.is_some_and(|rounds| rounds > 0))
    }

    /// `sub_516A10(character, 1)` без уточнения — оружие в руках, заряженное или нет.
    fn civilian_has_weapon(&self, body: usize) -> bool {
        self.try_body(body).is_some_and(|placement| {
            Self::body_weapon(placement, &self.level.item_tables).is_some()
        })
    }

    /// Перезарядка собственного контейнера `sub_599EA0` — тот же `Self::reload_body`, что у клавиши игрока: гражданский платит (`mp2reload`) и получает отказ (`sub_566AD0`) как тело игрока.
    fn civilian_reload(&mut self, body: usize) -> bool {
        self.reload_body(body).is_some()
    }

    /// `sub_545F70(entity->graphHuman(), 1 | 2)` — испуганный гражданский бежит и перестаёт, когда испуг прошёл. Тот же [`Self::set_gait`], что у кнопок позы: смена походки переоценивает `mp_per_hex` и сбрасывает оверлей дальности, как у игрока.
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

    /// `sub_5B59A0` — ближайший объект типа `7`.
    /// ОТСТУПЛЕНИЕ: всегда `None` — у порта нет индекса типизированных объектов уровня движка, 40-процентная ветка состояния `8` недостижима и каждый гражданский идёт к своей точке маршрута; не приближено другим списком объектов — гражданские оказались бы там, куда движок их не шлёт.
    fn civilian_interest_cell(&mut self, _body: usize) -> Option<usize> {
        None
    }

    fn take_civilian_hit(&mut self, body: usize) -> Option<Option<ai_node::CivilianAttacker>> {
        self.try_body_mut(body)?.civilian_hit.take()
    }

    fn patrol_walk(&mut self, body: usize, target: usize) -> bool {
        let Some(path) = self.ai_patrol_path_after_draw(body, target) else {
            return false;
        };
        self.start_ai_move(body, &path)
    }

    // Швы БОТОВ.

    /// `sub_5B4CB0(myId, &out, 256)` / `sub_5B4E00(..., zone)`. Фильтр — ВИД ЧЕЛОВЕК, `sub_516AC0(entity) & 256` ([`registry::EntityWord::kind`] & [`registry::KIND_PEOPLE`]), а НЕ враждебность: подстановка `Self::hostile_between` опровергнута дочитанным дизассемблером —
    /// боевой фильтр с отношением живёт в ОТДЕЛЬНОМ `sub_5B4950` (там и проверка атакуемости техники), сервисный читает только вид. Видимый мирный человек — допустимая цель (рекламный бот ходит за прохожим), видимая техника (`0x200`) маску не проходит.
    /// Про свободную подходную клетку остаётся в силе: поправлен был [`Self::bot_approach_cell`], не этот фильтр. ЗОНА `sub_5B4E00` воспроизведена: кандидат торгового бота должен стоять на одной из его клеток (`sub_5B5C70`).
    fn bot_visible_targets(&mut self, body: usize, zone: Option<ai_bot::BotZone>) -> Vec<usize> {
        let cells = zone.map(|zone| self.bot_zone_cells(zone));
        self.visible_bodies_matching(body, |other| {
            if self.is_gone(other) {
                return false;
            }
            // `sub_516AC0(entity) & 256` — буквально: бит вида «человек», составные виды (`0x300` и сочетания) бит не теряют.
            let is_human = self
                .world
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

    /// `sub_55C270(entity, 0, &out, 4)`, пересечённая с зоной, когда у класса она есть. Волна — `Self::ai_patrol_draw`: `PassField`, ограниченный очками хода (`MPLimitDrv` для режима `4` движка). Пересечение — [`crate::logic::ai_node::keep_reachable`] (`sub_5B54F0`) наоборот:
    /// движок фильтрует зону волной, здесь волна фильтруется зоной, набор тот же.
    fn bot_reachable_cells(&mut self, body: usize, zone: Option<ai_bot::BotZone>) -> Vec<usize> {
        let Some(here) = self.body_hex(body) else {
            return Vec::new();
        };
        let budget = self.body_budget_hexes(body);
        if budget == 0 {
            return Vec::new();
        }
        let Some(field) = self.mover_wave(body, here) else {
            return Vec::new();
        };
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

    /// `sub_55CC20(target)` + `sub_55CAA0(target)` — куда идти, чтобы дойти до цели: ПОДХОДНАЯ клетка, а не клетка цели.
    /// Ответ движка — в `dword_70FFD0`, таблице «во что упёрлась волна», которую пишут колбэки флуда: на каждого занявшего `[0]` — дешевейшая дистанция упора, `[1]/[2]` — СВОБОДНАЯ клетка границы, от которой волна отступила (`{ДИЗ 0x55AD0B/0x55AD12}`: `sub_55AC80` хранит `a2`/`a3`, РАСШИРЯЕМЫЙ гекс).
    /// `thinkAttack` флудит в режиме 5 (`0x59b03b push 5`) и читает запись цели; `rec[0] == -1` — гейт «к цели нельзя подойти» (`sub_55CC20`, `0x6956B0`).
    /// Строить таблицу рядом с волной не нужно: её УЖЕ строит [`crate::logic::path::PassField`] — карта блокировщиков = тот же набор записей по тому же min-правилу (`nd < existing.cost`), [`crate::logic::path::Blocker::from`] = та же свободная граница; сброс по флуду (преамбула `sub_55A080`, 256 троек = −1) — свежий [`PassField::compute`].
    /// Весь шов: флуд от клетки бота по живой занятости, чтение записи цели, ответ записанной клеткой; `None`, когда волна тела не встретила (в том числе «остров»), — узел паркуется в покое, как при пустом ответе движка.
    fn bot_approach_cell(&mut self, body: usize, target: usize) -> Option<usize> {
        if self.is_gone(body) || self.is_gone(target) {
            return None;
        }
        let here = self.body_hex(body)?;
        // Волна погони (`sub_55A080`, mode 5): занятые клетки блокируют и ПИШУТСЯ в таблицу подходов. Хвост «давить врагов» `sub_55C3F0` не при чём — он ветки ТЕХНИКИ, а боты пешие ([`Self::walker_occupancy`] остаётся при своих вызывающих).
        let field = self.mover_wave(body, here)?;
        let id = u32::try_from(target).ok()?;
        field.blocker(id).map(|blocker| blocker.from)
    }

    /// `sub_5B71F0(myId, &(mine + (1, 1, 1)), &activity, &error)` — «починка» бота-ремонтника. Стреляет: раньше отвечал `false` безусловно (читали, что выстрелу нужна цель-тело), но `sub_5B71F0` по байтам цели не имеет — дескриптор называет САМОГО СТРЕЛКА (`0x5b72f0 push esi`, `esi` = `[ebp+8]`).
    /// `Self::shoot_at_point` — эта фабрика; ремонтник стоит над работой и три хода стреляет из своего `hcyber` себе под ноги. Точка — `sub_59B200`: мировая позиция бота плюс `1.0f` по каждой из трёх осей (константа из байтов, не из декомпилятора: `0x59b328 movss xmm0, [0x68210c]`, там `00 00 80 3f`).
    fn bot_repair_shot(&mut self, body: usize) -> bool {
        let Some(position) = self.try_body(body).map(|placement| placement.position) else {
            return false;
        };
        self.shoot_at_point(
            body,
            [position[0] + 1.0, position[1] + 1.0, position[2] + 1.0],
        )
    }

    /// Шов автобуса заполнен настоящей высадкой (`Self::drop_all_passengers` = `sub_598770` целиком; `N2.3`).
    /// ⛔ Боевого вызывающего у высадки НЕТ: состояние `2` (`BusState::DropPassengers`) достижимо только через маршрут, а маршрутов в 1.64 нет (`crate::logic::ai_bus`: резолв имени маршрута `0x41E330` — `xor eax,eax; ret 4` целиком) ⇒ шов верен, остановка автобуса недостижима, как и у оригинала.
    /// `Self::retire_crew_of` и `Self::forget_body_number` высадку НЕ зовут — делают своё.
    fn bus_drop_passengers(&mut self, body: usize) -> bool {
        self.drop_all_passengers(body)
    }

    /// Слот 3 `SimpleBusRoute` ([`crate::logic::ai_bus::BusRoute::classify`]). Без маршрута — `0`, как
    /// отвечал шов до 1.8 (ремастер).
    fn bus_cell_kind(&self, body: usize, cell: usize) -> ai_bus::RouteCell {
        match (self.bus_route_of(body), self.route_xy_of_hex(cell)) {
            (Some(route), Some(xy)) => route.classify(xy),
            _ => ai_bus::RouteCell::Plain,
        }
    }

    /// Слот 4 с `1` — первая клетка маршрута.
    fn bus_entry_cell(&mut self, body: usize) -> Option<usize> {
        let (cell, _) = self.bus_route_of(body)?.entry(None)?;
        self.hex_of_route_xy(cell)
    }

    /// Слот 5 — нога маршрута в гексах, в порядке хода, без клетки, на которой автобус стоит
    /// (путь порта её не включает). Вне маршрута у `game.exe` исключение `"SimpleBusRoute: "`
    /// (`0x5174C4`); у порта `None` — узел сдаёт ход.
    fn bus_next_leg(&mut self, body: usize, from: usize) -> Option<Vec<usize>> {
        let route = self.bus_route_of(body)?;
        let Some(leg) = self.route_xy_of_hex(from).and_then(|xy| route.next_leg(xy)) else {
            eprintln!(
                "kdrport level {}: SimpleBusRoute: bus #{body} at hex {from} is off its route",
                self.level.name
            );
            return None;
        };
        let path: Vec<usize> = leg
            .into_iter()
            .filter_map(|xy| self.hex_of_route_xy(xy))
            .skip_while(|&hex| hex == from)
            .collect();
        (!path.is_empty()).then_some(path)
    }

    /// `sub_5977D0`: на собственном габарите автобуса нет никого, кроме него.
    fn bus_lane_clear(&mut self, body: usize) -> bool {
        self.bus_route_of(body).is_some()
            && self
                .body_hex(body)
                .is_some_and(|hex| self.bus_footprint_free(body, hex))
    }

    fn bus_take_off_map(&mut self, body: usize) {
        if self.bus_route_of(body).is_some() {
            self.take_bus_off_map(body);
        }
    }

    /// Хвост состояния `5` (`game.exe` `sub_50F270`): габарит на клетке входа занят — ещё ход
    /// снаружи; свободен — поставить с курсом на вторую клетку маршрута.
    fn bus_put_on_map(&mut self, body: usize, cell: usize) -> bool {
        let Some(route) = self.bus_route_of(body) else {
            return false;
        };
        let toward = route
            .entry(None)
            .and_then(|(_, next)| next)
            .and_then(|xy| self.hex_of_route_xy(xy));
        if !self.bus_footprint_free(body, cell) {
            return false;
        }
        self.put_bus_on_hex(body, cell, toward);
        true
    }

    /// `sub_5AD870(bus, &path, 0x42)` — ходьба ИИ по готовому пути.
    fn bus_drive(&mut self, body: usize, path: &[usize]) -> bool {
        self.bus_route_of(body).is_some() && self.start_ai_move(body, path)
    }

    /// Домашняя клетка `sub_598390` — где поставили торгового бота. Движок читает её из потока сейва, у порта его нет — hex размещения (на свежезагруженном уровне — та же клетка, а другого порт не порождает).
    fn bot_home_cell(&self, body: usize) -> Option<usize> {
        self.try_body(body).map(|placement| placement.hex)
    }

    // Шов АЛАРМИСТА.

    /// `*(byte)(entity->slot5() + 36) = 1` — принудить селектор паники тела в `shock`. Запись и чтение — две половины одного механизма, которых у порта не было связать: [`crate::logic::panic::PanicSelector::evaluate`] принимает флаг `forced_shock` («поле тела, аналога которого у порта нет»), `sub_59C6C0` — единственный писатель во всём движке ([`crate::logic::ai_civil`]).
    /// Применяется немедленной оценкой селектора: ветка движка `sub_5834E0` отвечает `shock` по флагу БЕЗ обращения к генератору, откладывать нечего.
    fn force_shock(&mut self, body: usize) {
        let table = std::mem::take(&mut self.level.panic_table);
        // Заимствование по частям ([`Self::body_of_mut`]): у тела правится паника, бросок идёт из общего генератора сцены.
        let Self {
            world: World { entities, rng, .. },
            ..
        } = self;
        if let Some(placement) = Self::body_of_mut(entities, body) {
            // Флаг `+36` ставится НА СЕЛЕКТОРЕ и живёт до первого чтения (открывающая ветка `sub_5834E0`). Немедленная оценка отвечает Shock по флагу, НЕ съедая его: флаг переживёт её и будет consumed ближайшей оценкой начала хода ([`Self::refresh_panic`]), шок алярмиста держится до его следующего хода.
            placement.panic.force_shock();
            let morale = placement.morale.unwrap_or(0);
            let before = placement.panic.state();
            let after = placement.panic.evaluate(&table, morale, true, false, rng);
            if before != after {
                eprintln!(
                    "kdrport level {}: alarmist body {body}: {before:?} -> {after:?} (forced)",
                    self.level.name
                );
            }
        }
        self.level.panic_table = table;
    }

    /// ≙ первая половина `sub_5AD060` (`sub_5AD200`): оценить селектор паники тела — мораль против `panic.txt`, флаг `+36` съедается первым — и вернуть состояние, которым синглтон парковал тело. Единственный вызывающий — `AiSide::panic_gate` на ПЕРВОМ кадре хода узла (строку показывает `sub_550B40`): оригинал оценивает панику ТОЛЬКО там (решение владельца сняло вторую дверь «по попаданию»).
    /// Побочный эффект — строка в ленту (`sub_550B40`): состоянию с поведением отвечает ключ `aiu_*_panic`, `%s` = отображаемое имя бойца (`sub_52B5B0`); пишется телу ЛЮБОЙ стороны (гейта «своё/чужое» нет). Экрана путь не открывает: `PanicScreen.txt` в поставке КДР нет, `sub_550B40` пишет только строку («просто в игровом логе справа внизу пишется»).
    /// `None` — «тела/морали/таблицы нет», вызывающий читает как `Normal`.
    fn refresh_panic(&mut self, body: usize) -> Option<panic::PanicState> {
        if self.level.panic_table.is_empty() {
            return None;
        }
        let table = std::mem::take(&mut self.level.panic_table);
        // Заимствование по частям, как у `force_shock`: селектор правится у тела, бросок идёт из общего генератора, строка — из str_res в общую ленту.
        let Self {
            messages,
            level: LevelData { strings, .. },
            world: World { entities, rng, .. },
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
        // `sub_550B40`: ключ по состоянию; у `normal` поведения нет — сообщений не бывает.
        if panic::PanicPlayer::has_behaviour(state) {
            let key = match state {
                panic::PanicState::Shock => panic::LOG_KEY_SHOCK,
                panic::PanicState::Panic => panic::LOG_KEY_PANIC,
                panic::PanicState::Berserk => panic::LOG_KEY_BERSERK,
                panic::PanicState::Normal => unreachable!("has_behaviour отсеял"),
            };
            let line = crate::data::str_res::format1(strings.get(key), &placement.display_name);
            messages.lines.push(line);
        }
        self.level.panic_table = table;
        Some(state)
    }

    fn turn_toward(&mut self, body: usize, target: usize) -> bool {
        self.start_ai_turn(body, target)
    }

    fn sweep_turn(&mut self, body: usize, leg: u32) -> bool {
        self.start_sweep_leg(body, leg)
    }

    /// `sub_596A40(group, self, 0, &target, range)` — рассылка, поднимающая `enemy_reported` у союзников, которые врага сами не видели. ДОКАЗАНО ДИЗАССЕМБЛЕРОМ для радиуса (`0x5a67da movss xmm0, [0x697c3c]`; `0x697c3c` = `00 00 b0 41` = `22.0f`) и формы: `sub_596A40` обходит список узлов группы,
    /// пропускает вызывающего, считает 3-D дистанцию между мировыми точками тел и зовёт слот `+36` у каждого в радиусе. Радиус — аргумент класса-отправителя, не константа сцены: [`ai_node::AI_ALERT_RANGE_ASSAULT`] (22.0) у штурмовика/патруля, [`ai_node::AI_ALERT_RANGE_FIXED`] (34.0, `0x697c20`, `00 00 08 42`) у гвардии.
    /// Приёмник `sub_5A5460` хранит БЛИЖАЙШИЙ доклад — воспроизведено ниже.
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
        // Сначала решается, затем пишется: тест «ближайший доклад побеждает» читает сетку, а запись заимствует placements мутабельно.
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
            // `sub_5A5460`: при уже записанном докладе новый побеждает, только если его клетка ближе к СЛУШАТЕЛЮ, чем записанная.
            let replace = match placement.reported_enemy_at {
                None => true,
                Some(stored) => match self.hex_world_point(stored) {
                    Some(stored_point) => {
                        distance3(listener, enemy_pos) < distance3(listener, stored_point)
                    }
                    // Записанная клетка, которая не разрешается, хуже любого живого доклада.
                    None => true,
                },
            };
            if replace {
                told.push(index);
            }
        }
        for index in told {
            self.body_mut(index).reported_enemy_at = Some(enemy_hex);
            // Вместе с клеткой пишется репортёр (у оригинала это поле `+48` узла: непустой номер и «ждёт», и «кто принёс», `sub_5A5460`).
            self.body_mut(index).reported_enemy_reporter = Some(body);
        }
    }

    /// Хвост `sub_5A5230` (`ShotAt`) и `sub_5A5000` (`Reported`): отдать узлу клетку погони и снять флаг, который её предложил (`*(this+68) = 0` / `*(this+12) = 0`): один выстрел не запускает ту же погоню на каждом следующем ходу.
    fn take_pursuit_trigger(
        &mut self,
        body: usize,
        which: ai_node::PursuitTrigger,
    ) -> Option<usize> {
        // Движок берёт не саму клетку триггера, а случайную достижимую из диска вокруг неё (`sub_5B47D0` радиуса 3/1 → `sub_5B54F0` → `sub_5B54A0`) — [`Self::ai_scatter_pursuit_cell`]. Флаг снимается так же одноразово.
        let placement = self.try_body_mut(body)?;
        let cell = match which {
            ai_node::PursuitTrigger::ShotAt => placement.shot_at_from.take(),
            ai_node::PursuitTrigger::Reported => {
                // Доклад уносит с собой и репортёра: поля синхронны.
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

    /// Состояние-гейт `sub_5A44A0`: движок не ПОДНИМАЕТ флаг «в меня стреляли», пока узел в состоянии `2`, `3` или `4`; порт поднимает его на теле при уроне и снимает здесь на кадрах, когда движок отказал бы.
    fn forget_being_shot_at(&mut self, body: usize) {
        if let Some(placement) = self.try_body_mut(body) {
            placement.shot_at_from = None;
        }
    }

    /// «Выбыла ли эта сущность» — опрос-замена события 3 (`sub_518BC0` рассылает смерть `{жертва, убийца, 0}` подписчикам кода 3, то есть Patrol/Assault; [`crate::logic::ai_turn::AiWorld`]). Тела нет в реестре — тоже «выбыл»: узел не может продолжать держать его в поле.
    fn body_gone(&self, _body: usize, other: usize) -> bool {
        self.try_body(other)
            .is_none_or(|placement| placement.is_gone())
    }

    /// Assault-половина события 3 (`sub_5A4650`): репортёр доклада умер, доклад снят целиком (`+48 = 0`): «сообщили» больше не открывает погоню.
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

    /// Замечание, остановившее ходьбу `body` — `{ДИЗ sub_5C0F20` → `sub_5AEB10(5, &enemy)}`. Снял — доставил: [`crate::logic::ai_turn::AiSide`] снимает телу «отходивший» и подаёт узлу `Interrupt::NewEnemy` (коды 4/5 → фаза 1, ход переснимается).
    fn take_walk_interrupt(&mut self, body: usize) -> Option<usize> {
        self.movement.sighting_interrupts.remove(&body)
    }

    /// Погасить ОДНО событие «кончились мувпоинты» тела — `MovementState::point_interruptions`.
    fn take_move_points_interrupt(&mut self, body: usize) -> bool {
        self.movement.point_interruptions.remove(&body)
    }

    /// Владелец играющей активности (`Self::activity_owner`).
    fn activity_owner(&self) -> Option<usize> {
        GameScene::activity_owner(self)
    }

    fn diagnostic_snapshot(&self) -> String {
        self.stall_snapshot()
    }
}

/// Как далеко несётся «я увидел врага!» — последний аргумент `sub_596A40`. ДОКАЗАНО ДИЗАССЕМБЛЕРОМ: `0x5a67da movss xmm0, dword ptr [0x697c3c]`, там (`0x697c3c`) `00 00 b0 41` = `22.0f`; та же константа в `thinkLookRound` и `thinkPursuit` и у `sub_5A13D0` — радиус тревоги группы, не радиусы патруля.
/// Сцена копии больше не держит: радиус приезжает аргументом [`AiWorld::alert_allies`] от класса-отправителя ([`ai_node::AI_ALERT_RANGE_ASSAULT`], [`ai_node::AI_ALERT_RANGE_FIXED`] = 34.0 у гвардии). Алиас ТОЛЬКО для тестов (в игровом коде — `ai_node::AI_ALERT_RANGE_*`).
#[cfg(test)]
pub(in crate::level::scene) const ALERT_RADIUS: f32 = ai_node::AI_ALERT_RANGE_ASSAULT;

/// Насколько близко должен лечь выстрел, чтобы заметило тело, не бывшее его целью. ДОКАЗАНО ДИЗАССЕМБЛЕРОМ: `sub_5A44A0` сравнивает дистанцию с `[0x697c18]` (`0x5a4511 movss xmm0, dword ptr [0x697c18]`, `0x5a451c comiss xmm0, xmm1`, `0x5a451f ja`), там (`0x697c18`) `00 00 a0 40` = `5.0f`. ЦЕЛЬ выстрела замечает на любой дистанции.
pub(in crate::level::scene) const NEAR_MISS_RADIUS: f32 = 5.0;

/// Обычная 3-D дистанция между мировыми точками — в ней меряются оба радиуса (`sub_596A40` и `sub_5A44A0` квадрируют три разности и берут один `sqrt`).
pub(in crate::level::scene) fn distance3(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}
