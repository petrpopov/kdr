//! Действия тела стороны ИИ: цепочка атаки и `AiSide::act`.

use super::*;

impl AiSide {
    pub(super) fn attack_chain(
        &mut self,
        world: &mut dyn AiWorld,
        body: usize,
        sensed: &Sensed,
        from_base: bool,
    ) -> Option<Act> {
        let target = sensed.target?;

        // Фиксированный класс выбирает, где стоять, ПЕРВЫМ и один раз за ход. На `false` победитель — клетка, которую он уже занимает, и движок падает прямо в половину «повернуться и стрелять» в том же проходе; так и здесь.
        // Какой компаратор выбирает, и есть разница между классами (`comparator_for`); `None` — `FixedTechEnemyNode`, который не выбирает вовсе.
        let kind = if sensed.assault {
            // У штурмового класса выбор клетки делает `sub_5A5730` ([`AiWorld::firing_cell`] ниже); через `reposition` он не ходит.
            None
        } else {
            Self::comparator_for(sensed, from_base)
        };
        // ОДНА возможность хода тратится при любом исходе ветки, потому что оба места движка пишут поле фазы: `thinkBase` ставит `2` и на пути «могу попасть отсюда» (`0x59D0xx`), чем останавливает собственный блок `thinkAttack` в том же ходе. Поэтому вставка идёт и когда клетка не выбрана.
        let first_pass = self.repositioned.insert(body);
        if let Some(kind) = kind {
            if first_pass && world.reposition(body, target, kind) {
                return Some(Act::Reposition { body, target });
            }
        }

        // `sub_5A5730`: «взять цель» штурмового класса. Тело: state=2/phase=2 в САМОМ ВЕРХУ (это делает `tick_fixed`), затем резерв очков хода (лестница {0→2→1} внутри [`AiWorld::firing_cell`]), диск вокруг СЕБЯ, редукция, лучший AssaultHex-компаратором. ПОБЕДИТЕЛЬ ПИШЕТСЯ В ПАРУ CHASE-ПОЛЕЙ `+72/+76` (та же клетка погони),
        // и только если он не своя клетка: маршрут `0x3A7` и `return 1`. Победитель == своя клетка → `0`, вызывающий падает к триггерам/выстрелу тем же кадром, как и здесь, провалом в поворот-выстрел ниже.
        if sensed.assault && first_pass {
            if let Some(cell) = world.firing_cell(body, target) {
                if let Some(Node::Assault(node)) = self.nodes.get_mut(&body) {
                    node.set_remembered_enemy(Some(cell));
                }
                if world.body_hex(body) != Some(cell) && world.patrol_walk(body, cell) {
                    return Some(Act::Reposition { body, target });
                }
            }
        }

        // УГОЛ ПЕРВЫМ: `thinkAttack` проверяет `fabs(wanted - facing)` против `AIM_EPSILON` раньше всего и при провале ставит `RotateActivity` вместо выстрела (ветка `sub_5B81F0(..., 0x87)` в `sub_59CEB0`); без этого порт стрелял, куда бы ни смотрело тело.
        if !sensed.turned_onto_target && world.turn_toward(body, target) {
            return Some(Act::Turn { body, target });
        }
        // Осанка штурмовика по ЗДОРОВЬЮ (`sub_5A5B10`, `{ДИЗ 0x5A627F}`): `sub_510BE0` (доля здоровья) против 0.6: здоров → `sub_5B6D80` (встать, если сидит), ранен → `sub_5B6D30` (сесть, если стоит); no-op в нужной стойке, отказ цены решением не мешает (возврат движок игнорирует).
        // Стоит ПОСЛЕ доворота и до оружия/гранаты/выстрела, как в теле; у `assaulttech` (тело `sub_5AB170`) этой строки нет, как и гранатной ветки ниже. Доходит только «прицелившийся» проход: у движка ветка кода 1 («подойдем поближе») выходит раньше проверки угла.
        if sensed.assault && !sensed.assault_tech && sensed.aimed_at_target {
            let _ = world.stance_by_health(body);
        }
        // Гранатная ветка thinkAttack (`5A5B10:375-475`) между доворотом и выстрелом, в порядке тела. Гейт с побочками (`sub_5B7900` ПЕРЕКЛЮЧАЕТ руки, `sub_5B77E0(AssaultWC)` ставит штурмовое оружие) живёт в шве; `true`: бросаем, следующий `fire` уходит в ThrowActivity через активный предмет.
        // Отказ броска (`sub_5B71A0 == 0`, в т.ч. «небезопасно» `sub_5B5E50` внутри) — `*(this+12) = 3`: ход сдан (ветка НЕ падает к выстрелу). Провал ГЕЙТА наоборот: падение к выстрелу тем же кадром (`false` шва). Тело `sub_5A5B10` только у `assault`; у `assaulttech` (`sub_5AB170`) гранатного гейта нет вовсе (ни одного `sub_5B7900` в callee).
        if sensed.assault && !sensed.assault_tech && world.arm_grenade(body, target) {
            if world.fire(body, target) {
                return Some(Act::Fire { body, target });
            }
            // Отказ броска (`sub_5B71A0 == 0`): фаза 3, ход сдан.
            self.spent.insert(body);
            return Some(Act::GaveUp { body });
        }
        // `Fixed::thinkAttack` (`sub_59CEB0`, default-ветка) САДИТСЯ перед выстрелом: `sub_5B6D30` сразу после пройденной проверки угла, перед `sub_5B6CA0`/`sub_5B71A0`. «Стреляет сидя» — штатное поведение класса; no-op, если уже сидит; отказ по MP выстрелу не мешает. У Patrol (`sub_5A00D0`) и техники этих вызовов нет.
        if sensed.aimed_at_target && !sensed.assault && !sensed.patrols && !sensed.tech {
            let _ = world.sit_down(body);
        }
        // `Patrol::thinkAttack` (`sub_5A00D0`) после доворота: граната ПЕРВОЙ и без гейта «зацепит ли кучу» (у штурмовика он есть): `sub_5B7900` → `sub_5B71A0`; бросок не встал — ствол `sub_5B77E0(PatrolWeaponComparator)` → `sub_5B6CA0` (в `fire`) → `sub_5B71A0`; ствола нет — `*(this+12) = 3`, ход сдан.
        // Руки перекладываются здесь, поэтому «прицелен» переспрашивается у мира уже со стволом в руках: `sense` снимал руки гейта верха, где у патруля граната.
        let mut aimed = sensed.aimed_at_target;
        if sensed.patrols && !sensed.tech {
            if world.switch_to_grenade(body) == Some(true) && world.fire(body, target) {
                return Some(Act::Fire { body, target });
            }
            match world.equip_best_weapon(body, crate::logic::ai_inv::WeaponComparator::Patrol) {
                Some(false) => {
                    eprintln!(
                        "kdrport ai: body #{body} gives up its turn: no grenade throw at #{target} and no gun to fire (sub_5A00D0, phase 3)"
                    );
                    self.spent.insert(body);
                    return Some(Act::GaveUp { body });
                }
                Some(true) => aimed = world.aimed_at(body, target),
                None => {}
            }
        }
        // `sub_5B6CA0` — бросок режима огня перед `sub_5B71A0` у всех трёх человеческих классов (`sub_59CEB0`, `sub_5A00D0`, `sub_5A5B10`). Гейт «хватит ли ОД» ([`Sensed::aimed_at_target`]) должен видеть уже брошенный режим: прежде бросок жил внутри выстрела, а гейт смотрел режим расстановки (прицельный) — тело, которому прицельный не по карману, не стреляло никогда.
        if !sensed.tech && world.roll_fire_mode(body) {
            aimed = world.aimed_at(body, target);
        }
        // Ходячие ЛЮДИ (`patrol` — `sub_5A00D0`, `assault` — `sub_5A5B10`) различают, ЧТО отказало: фабрика или линия огня.
        if (sensed.patrols || sensed.assault) && !sensed.tech {
            return self.walker_shot(world, body, target, sensed, from_base, aimed);
        }
        if aimed && world.fire(body, target) {
            return Some(Act::Fire { body, target });
        }
        // Машина повёрнута на цель, а фабрика `sub_5B7360` отказала (`sub_5283B0`: нет оружия `2`, патронов `1`, ОД `3`, дальности `4`). Своей проверки ОД перед фабрикой у техники нет: вызов идёт сразу за проверкой угла,
        // отказ синхронный и ставит фазу `3` — ход сдан {ДИЗ 0x5A97CC comiss AIM_EPSILON → 0x5A9876 call sub_5B7360 → 0x5A9880 jz → 0x5A9926 mov [edi+10h], 3; так же 0x5A853A → 0x5A85EA у `sub_5A80B0` и 0x5AB9E6 → 0x5ABA96 у `sub_5AB170`}.
        // Ни игнор-списка, ни «подойдём поближе» (`sub_530FD0`, 0x5A96A2/0x5AB812 — только ветка прерывания `1`, нет линии огня), ни приседа: сближение — только выбор клетки в начале хода выше. Прежде нехватка ОД после первого выстрела уводила танк в подход (лог 2026-10-15 23-55-22, cityhall).
        if sensed.tech && !world.line_refused(body, target) {
            if sensed.out_of_reach {
                eprintln!(
                    "kdrport ai: body #{body} gives up its turn: target #{target} is beyond the machine's tech.txt range (aiu_out_of_rng, sub_5283B0 code 4)"
                );
            } else {
                eprintln!(
                    "kdrport ai: body #{body} gives up its turn: the machine's shot at #{target} was refused by the shot factory (move points / ammunition, sub_5B7360 -> phase 3)"
                );
            }
            self.spent.insert(body);
            return Some(Act::GaveUp { body });
        }
        // Отказ ВЫСТРЕЛА: у оригинала доживший до фабрики выстрел не отказывает ([`Sensed::aimed_at_target`]), а здесь мир ещё может (чужое не-враждебное тело на линии, соревновавшийся расход очков). Падение к `None` крутило кадр впустую до сторожа бюджета и ход за ходом складывалось в цикл «отход — подход — отход»:
        // первый отказ — падение к «подойдем поближе» ниже; повторный В ТОМ ЖЕ ХОДУ — ход сдан.
        if aimed && !self.fire_refused.insert(body) {
            self.spent.insert(body);
            // Диагностика (владелец: «стоит напротив и ничего не делает»): почему тело сдало ход, одной строкой на ход.
            eprintln!(
                "kdrport ai: body #{body} gives up its turn: the shot at #{target} was refused twice in this turn (line of fire / blocked by a body / points) and there is no second action"
            );
            return Some(Act::GaveUp { body });
        }
        // «подойдем поближе» с half-route (`sub_530FD0`) у ШТУРМОВИКА и ПАТРУЛЯ (callers `sub_530FD0`: `5A5B10`, `5A00D0`, `5A9000`, `5AB170`); фиксированный лист маршрута в коде 1 не строит вовсе.
        if (sensed.assault || sensed.patrols)
            && sensed.approach_route
            && world.approach(body, target)
        {
            return Some(Act::Approach { body, target });
        }
        // «нет линии огня - добавляем врага в список игнорирования»: здесь цель попадает в список игнорирования узла: `sub_576700` движка пушит СУЩНОСТЬ, и числом её знает только эта функция, а прерывание `1` в `tick_attack` уже подтвердило наличие следующей цели (`Inputs::next_target`).
        // Кадр сообщает ПЕРЕНАЦЕЛИВАНИЕ, а не сдачу: узел остаётся в `Attack` и стреляет в перефокусированную цель в одном из следующих кадров.
        if !aimed && sensed.turned_onto_target && sensed.next_target.is_some() {
            match self.nodes.get_mut(&body) {
                Some(Node::Fixed(node)) => node.push_ignored(target),
                Some(Node::Assault(node)) => node.push_ignored(target),
                // `patroltech`: `|PT|thinkAttack` код `1` — `sub_576700(this + 21)` ({ПСК sub_5A9000}); человеческий патруль сюда не доходит (`walker_shot`).
                Some(Node::Patrol(node)) => node.push_ignored(target),
                _ => {}
            }
            return Some(Act::Retarget {
                body,
                ignored: target,
            });
        }
        // Да-ветка `sub_5B60F0`: узел решил «сидит: встать и повторить попытку», очистил ignore и держит `phase = 2`; мир выполняет само вставание (`sub_5B6D80`) действием кадра. Отказ мира — [`Act::GaveUp`] через `None` ниже, чтобы сидячее тело не крутило кадр впустую.
        if let Some(Node::Fixed(node)) = self.nodes.get_mut(&body) {
            if node.take_stand_up_request().is_some() {
                if world.stand_up(body) {
                    return Some(Act::StandUp { body });
                }
                return None;
            }
        }
        // Подход недоступен (маршрут пуст или тело уже вплотную), ретаргета нет: прежний `None` держал `phase = Working` до сторожа бюджета кадра и складывал ход за ходом в цикл «топчется туда-сюда». Честный конец: узел переиграет попытку со свежего хода.
        eprintln!(
            "kdrport ai: body #{body} gives up its turn: target #{target} seen, aimed={}, turned={}, approach_route={}, assault={}, patrols={}, next_target={:?} -- no shot, no approach, no retarget",
            aimed,
            sensed.turned_onto_target,
            sensed.approach_route,
            sensed.assault,
            sensed.patrols,
            sensed.next_target,
        );
        self.spent.insert(body);
        Some(Act::GaveUp { body })
    }

    /// Хвост `thinkAttack` ходячих людей после доворота, гранаты и броска режима — две разные развилки отказа {ПСК `sub_5A00D0`, `sub_5A5B10`; одинаковы у обоих}:
    /// * синхронный отказ фабрики `sub_5B71A0` (ОД на брошенный режим, патроны): урон `sub_527160` доходит до цели ИЛИ ОД хватает не больше чем на две клетки (`sub_5B56C0(sub_5B5280) <= 2`) — фаза `3`, ход сдан; иначе фаза `1` — следующий проход заново выбирает клетку обстрела (`sub_59FD00`/`sub_5A5730`) и бросает режим. Повторный отказ в том же ходу сдаёт ход: у порта нет второго действия, которое разорвало бы круг;
    /// * линия огня (у движка — первая пуля очереди, прерывание `1`): цель в игнор-список (`sub_576700`); есть другая видимая цель — перенацеливание; нет — «подойдем поближе» ([`AiWorld::approach`]); пустой маршрут — фаза `3`.
    ///
    /// Прежде любой отказ вёл к подходу, а подход гейтился «клетка цели достижима» — её занимает цель, поэтому на деле любой отказ сдавал ход (лог 2026-10-14, полиция china_town).
    fn walker_shot(
        &mut self,
        world: &mut dyn AiWorld,
        body: usize,
        target: usize,
        sensed: &Sensed,
        from_base: bool,
        aimed: bool,
    ) -> Option<Act> {
        if !world.line_refused(body, target) {
            if aimed && world.fire(body, target) {
                return Some(Act::Fire { body, target });
            }
            // Отказ телом на линии мир записывает как отказ линии (у движка это та же первая пуля), поэтому вопрос задаётся заново.
            if !world.line_refused(body, target) {
                if self.fire_refused.insert(body) && !world.refused_shot_ends_turn(body, target) {
                    // Фаза `1`: тот же проход начинается заново — выбор клетки обстрела, доворот, бросок режима, выстрел. Повтор глубже одного уровня не идёт: второй отказ уже в `fire_refused`.
                    self.repositioned.remove(&body);
                    return self.attack_chain(world, body, sensed, from_base);
                }
                eprintln!(
                    "kdrport ai: body #{body} gives up its turn: the shot at #{target} was refused by the shot factory (move points / ammunition) and the target is within damage reach or two hexes is all it can walk (sub_5A00D0 / sub_5A5B10 phase 3)"
                );
                self.spent.insert(body);
                return Some(Act::GaveUp { body });
            }
        }
        match self.nodes.get_mut(&body) {
            Some(Node::Assault(node)) => node.push_ignored(target),
            Some(Node::Patrol(node)) => node.push_ignored(target),
            _ => {}
        }
        if sensed.next_target.is_some() {
            return Some(Act::Retarget {
                body,
                ignored: target,
            });
        }
        if sensed.approach_route && world.approach(body, target) {
            return Some(Act::Approach { body, target });
        }
        eprintln!(
            "kdrport ai: body #{body} gives up its turn: no line of fire at #{target}, no other target in sight, and no route to come closer (approach_route={})",
            sensed.approach_route
        );
        self.spent.insert(body);
        Some(Act::GaveUp { body })
    }

    /// Тело состояния, в котором узел, минимум порта (док модуля).
    pub(super) fn act(
        &mut self,
        world: &mut dyn AiWorld,
        body: usize,
        state: NodeState,
        sensed: &Sensed,
        from_base: bool,
    ) -> Option<Act> {
        // ...кроме ПАНИКЁРА: его узел идёт до проверки настроения, потому что узел и СТАВИТ настроение: `sub_59C6C0` пишет байт принудительного шока в верху тела, перед собственным гейтом паники; ответила ветка настроения ниже первой, класс запаниковал бы ровно один раз и больше никогда не думал бы ([`super::ai_civil`], соответствующее исключение в `tick`).
        if let Some(CivilianBehaviour::Alarmist) = sensed.civilian {
            return self.alarmist_step(body, world);
        }

        // Настроение первым: в оригинале это совсем другой драйвер.
        match sensed.mood {
            Mood::Frozen => return Some(Act::Frozen { body }),
            Mood::Fleeing => {
                return match sensed.target {
                    Some(from) if world.flee(body, from) => Some(Act::Flee { body, from }),
                    // Бежать некуда или не от чего: тело теряет ход, а не стоит, переспрашиваемое каждый кадр.
                    _ => {
                        self.spent.insert(body);
                        Some(Act::GaveUp { body })
                    }
                };
            }
            // Berserk доходит до того же акта, что спокойное тело ([`Mood`]).
            Mood::Normal | Mood::Berserk => {}
        }

        // Гражданский ни в одну боевую машину не попадает (ветка `civilian` в `tick`); он входит в СВОЮ, где и идёт весь его ход.
        match sensed.civilian {
            Some(CivilianBehaviour::Wanders { .. }) => return self.civilian_step(body, world),
            // Каждый из трёх новых классов ведёт весь свой ход здесь, по той же причине, что гражданский.
            Some(CivilianBehaviour::Bot { kind }) => {
                return self.bot_step(body, kind, world);
            }
            Some(CivilianBehaviour::Bus) => return self.bus_step(body, world),
            // Обработан выше, до диспетчера настроения.
            Some(CivilianBehaviour::Alarmist) => return self.alarmist_step(body, world),
            // `Indifferent` сдаёт ход В ТИКЕ (panic-гейт `sub_59AA50`), актором не становится; ветка — страховка на будущую проводку.
            Some(CivilianBehaviour::Indifferent) => {
                self.spent.insert(body);
                return Some(Act::GaveUp { body });
            }
            Some(CivilianBehaviour::Still) | None => {}
        }

        // Обзор — ТРИ плеча `RotateActivity`, а не счётчик простоя. Раньше `LookRound` падал в ветку сдачи и возвращал `None`, не помечая тело отходившим, и тело, вошедшее в обзор, просто стояло: его счётчик двигался только в кадры, когда никто не ходил, и живой прогон застрял на пятнадцати телах в этом состоянии, пока бюджет кадров не обрубил ход.
        // Плечо — собственный счётчик узла ПОСЛЕ тика этого кадра, и это совпадает с движком: `thinkBase`/`thinkFixed` ставит первое плечо на входе, так что плечо `0` — ход входа, `1` и `2` ставит сам обзор, и чтение `2` его кончает.
        if matches!(
            state,
            NodeState::Fixed(State::LookRound) | NodeState::Assault(AssaultState::LookRound)
        ) {
            let leg = match self.nodes.get(&body) {
                Some(Node::Fixed(node)) => node.look_step(),
                Some(Node::Assault(node)) => node.look_step(),
                // У `PatrolEnemyNode` обзора нет вовсе: сюда он по построению не доходит (охраны выше), счётчик читать не у кого.
                Some(Node::Patrol(_)) => 0,
                // Ни у одного гражданского узла состояния обзора нет: охрана выше выбрать его не может, а `CivilianNode`, каким-то образом попавший сюда, счётчика плеча не имеет.
                Some(Node::Civilian(_) | Node::Bot(_) | Node::Bus(_) | Node::Alarmist(_))
                | None => 0,
            };
            if world.sweep_turn(body, leg) {
                return Some(Act::Sweep { body, leg });
            }
            // Поворачивать некуда: кончить ход, а не держать.
            self.spent.insert(body);
            return Some(Act::GaveUp { body });
        }

        match state {
            NodeState::Fixed(state) => self.act_fixed(world, body, state, sensed, from_base),
            NodeState::Assault(state) => self.act_assault(world, body, state, sensed, from_base),
            NodeState::Patrol(state) => self.act_patrol(world, body, state, sensed, from_base),
            // Обработано выше, до настроения и обзора: весь ход гражданского — `CivilianNode::tick`, он до диспетчера класса не доходит. То же для трёх новых классов, чьи ходы целиком `bot_step`, `bus_step` и `alarmist_step`; достижимо, только когда `sense` передумал про тело между кадром постройки узла и этим.
            NodeState::Civilian(_)
            | NodeState::Bot(_)
            | NodeState::Bus(_)
            | NodeState::Alarmist => self.finish_act(body, None),
        }
    }

    /// Конец `act`: ни одно действие не удалось — тело сдаёт ход ([`Act::GaveUp`]).
    fn finish_act(&mut self, body: usize, acted: Option<Act>) -> Option<Act> {
        match acted {
            Some(act) => Some(act),
            // Была цель, но ни одно действие не удалось (док модуля).
            None => {
                self.spent.insert(body);
                Some(Act::GaveUp { body })
            }
        }
    }

    /// Состояния стационарного листа.
    fn act_fixed(
        &mut self,
        world: &mut dyn AiWorld,
        body: usize,
        state: State,
        sensed: &Sensed,
        from_base: bool,
    ) -> Option<Act> {
        let acted = match state {
            State::Attack => self.attack_chain(world, body, sensed, from_base),
            // `sub_5B8230`, общая ходьба к предмету: прибытие зовёт `sub_5B64B0` («возьмем, если сможем») и в любом случае переводит узел в `Return2Base`, как диспетчер помощника на `return 0`.
            State::KitTake => {
                let cell = match self.nodes.get(&body) {
                    Some(Node::Fixed(node)) => node.kit_target(),
                    _ => None,
                };
                match cell {
                    Some(cell) if world.body_hex(body) == Some(cell) => {
                        let taken = world.take_kit(body, cell);
                        if let Some(Node::Fixed(node)) = self.nodes.get_mut(&body) {
                            node.set_state(State::Return2Base);
                            node.set_kit_target(None);
                        }
                        return Some(Act::TakeKit { body, taken });
                    }
                    Some(cell) => {
                        if world.patrol_walk(body, cell) {
                            return Some(Act::Patrol { body });
                        }
                        // Пустой маршрут: помощник оригинала возвращает 0, и ДИСПЕТЧЕР пишет состояние 3 (`Return2Base`) для этого тела; остаться в KitTake значило бы крутить GaveUp вечно, потому что выходит оттуда только `sub_machine_finished`, а порт ведёт его от самого подбора.
                        if let Some(Node::Fixed(node)) = self.nodes.get_mut(&body) {
                            node.set_kit_target(None);
                            node.set_state(State::Return2Base);
                        }
                        None
                    }
                    None => None,
                }
            }
            // Патрулирующее тело идёт ногу патруля; остальное в этих состояниях кончается само (ветка повтора `tick_base`, счётчик шага `tick_look_round`).
            State::Base if sensed.patrols && sensed.target.is_none() => {
                let walked = self.patrol_step(body, world);
                // В любом случае ход тела кончен: оно или пошло к своей точке, или идти некуда, а переспрашивать каждый кадр держало бы ход открытым.
                self.spent.insert(body);
                return walked.then_some(Act::Patrol { body });
            }
            // `thinkReturn2Base`: спавн-клетка приходит из мира ([`AiWorld::spawn_hex`], `PopulationPlacement::spawn_hex`), ходьба домой тем же маршрутом+MoveActivity (`0x227`), каким ходит патруль. «Маршрут пуст»: тело доигрывает ход; random-из-диска базы (`sub_5B54A0`) не воспроизводим и остаётся задокументированной разницей.
            //
            // У ТЕХНИКИ то же state 2 — `sub_5A8910`, возврат НАПРАВЛЕНИЯ: доворот на курс расстановки, а не путь на клетку. Тело не ходит, поэтому `at_home` у него всегда true; иначе состояние мгновенно сваливалось бы в Base и разворот не играл бы вовсе.
            State::Return2Base if sensed.tech => {
                // Ветка `fixedtech` (контракт §2.4); `patroltech` листом больше не ведётся (`PatrolNode`). Курс восстановлен: Base.
                if sensed.at_spawn_heading {
                    // Курс восстановлен: тик следующим проходом снимет узел в Base.
                    return None;
                }
                let heading = world.spawn_facing(body)?;
                if world.turn_to_heading(body, heading) {
                    return Some(Act::ReturnHeading { body });
                }
                None
            }
            State::Return2Base => {
                let home = world.spawn_hex(body)?;
                if world.body_hex(body) == Some(home) {
                    // На месте: `tick_return_to_base` следующим проходом снимет узел в `Base` (at_home из мира).
                    return None;
                }
                if world.patrol_walk(body, home) {
                    return Some(Act::Patrol { body });
                }
                // Пустой маршрут — «в диске базы» у движка; здесь честный конец хода.
                self.spent.insert(body);
                Some(Act::GaveUp { body })
            }
            State::Base => return None,
            // Ходьба к запасённой клетке предмета и `sub_5B8460` на ней. Без запаса (мир не ответил `weapon_site`) тело доигрывает ход: случай «оружия нигде нет».
            State::WeaponSearch | State::WeaponTake => {
                let cell = match self.nodes.get(&body) {
                    Some(Node::Fixed(node)) => node.kit_target(),
                    _ => None,
                };
                let Some(cell) = cell else {
                    // Оружия нигде нет: тело доигрывает ход (мир ответил «предметов нет»).
                    self.spent.insert(body);
                    return Some(Act::GaveUp { body });
                };
                if world.body_hex(body) == Some(cell) {
                    // Прибытие: полный хвост `sub_5B8460` (подбор 1.5, граната, экипировка, нормализация ≤2) в мире. Его ответ всегда 1 при состоявшемся прибытии; узел идёт домой («взял, домой») независимо от того, прошёл ли ствол компаратору.
                    let taken = world.take_weapon_at(body, cell);
                    if let Some(Node::Fixed(node)) = self.nodes.get_mut(&body) {
                        node.set_state(State::Return2Base);
                        node.set_kit_target(None);
                    }
                    return Some(Act::TakeWeapon { body, taken });
                }
                if world.patrol_walk(body, cell) {
                    return Some(Act::Patrol { body });
                }
                // Маршрута нет: `sub_59F030`/`sub_5A30A0` отвечают «домой» (возврат к `thinkReturn2Base`), клетка предмета сбрасывается.
                if let Some(Node::Fixed(node)) = self.nodes.get_mut(&body) {
                    node.set_kit_target(None);
                    node.set_state(State::Return2Base);
                }
                None
            }
            // Выключен (`sub_5A4B90`). Остановленный узел ловится в `tick` до того, как его спросят об акте; ветка нужна, чтобы вызывающий, восстанавливающий сохранённый узел, не провалился в чужое поведение.
            State::Stopped => None,
            // Обработано выше, до диспетчера класса.
            State::LookRound => None,
        };
        self.finish_act(body, acted)
    }

    /// Состояния штурмового класса.
    fn act_assault(
        &mut self,
        world: &mut dyn AiWorld,
        body: usize,
        state: AssaultState,
        sensed: &Sensed,
        from_base: bool,
    ) -> Option<Act> {
        let acted = match state {
            AssaultState::Attack => self.attack_chain(world, body, sensed, from_base),
            // «|A|thinkPursuit: идем в заданную точку»: ходьба, которой `FixedEnemyNode` не делает, потому что такого состояния у него нет.
            AssaultState::Pursuit => {
                let walked = self.pursuit_step(body, world);
                self.spent.insert(body);
                return walked.map(|cell| Act::Pursue { body, cell });
            }
            // `thinkFixed` решил сам (простой, вход в обзор, охота за оружием) и сообщил ход через фазу, как `thinkBase`.
            AssaultState::Fixed => return None,
            // Тела `sub_5A7480`/`sub_5A7860` прочитаны: ходьба к chase-паре и подбор `sub_5B8460` на ней; единственный выход обоих `state = 0` (thinkFixed), взял или нет.
            AssaultState::WeaponSearch | AssaultState::WeaponTake => {
                let cell = match self.nodes.get(&body) {
                    Some(Node::Assault(node)) => node.remembered_enemy(),
                    _ => None,
                };
                match cell {
                    Some(cell) if world.body_hex(body) == Some(cell) => {
                        let taken = world.take_weapon_at(body, cell);
                        if let Some(Node::Assault(node)) = self.nodes.get_mut(&body) {
                            node.set_remembered_enemy(None);
                            node.set_state(AssaultState::Fixed);
                        }
                        return Some(Act::TakeWeapon { body, taken });
                    }
                    Some(cell) => {
                        if world.patrol_walk(body, cell) {
                            return Some(Act::Patrol { body });
                        }
                        // Маршрут пуст: «target_cell = своя клетка, return 1» тела `sub_5A7480`: следующий проход читает «стоим на ней» и завершает через подбор. Здесь сброс клетки, состояние снимет тик тем же способом.
                        if let Some(Node::Assault(node)) = self.nodes.get_mut(&body) {
                            node.set_remembered_enemy(None);
                        }
                        None
                    }
                    None => None,
                }
            }
            // `sub_5A6F40`: общий ходячий помощник `sub_5B8230(this+72)` над chase-парой: ходьба к запомненной клетке, на прибытии подбор (`sub_5B64B0`, хвост помощника) и `state = 0`; пустой маршрут — тот же «0» без подбора. Если состояние возвращало бы `None`, тело рапортовало бы `GaveUp`, ни разу не шагнув к погоне.
            AssaultState::WaitMove => {
                let cell = match self.nodes.get(&body) {
                    Some(Node::Assault(node)) => node.remembered_enemy(),
                    _ => None,
                };
                match cell {
                    Some(cell) if world.body_hex(body) == Some(cell) => {
                        let taken = world.take_kit(body, cell);
                        if let Some(Node::Assault(node)) = self.nodes.get_mut(&body) {
                            node.set_state(AssaultState::Fixed);
                        }
                        return Some(Act::TakeKit { body, taken });
                    }
                    Some(cell) => {
                        if world.patrol_walk(body, cell) {
                            return Some(Act::Patrol { body });
                        }
                        // Пустой маршрут: помощник ответил «0»: в thinkFixed.
                        if let Some(Node::Assault(node)) = self.nodes.get_mut(&body) {
                            node.set_state(AssaultState::Fixed);
                        }
                        None
                    }
                    None => {
                        if let Some(Node::Assault(node)) = self.nodes.get_mut(&body) {
                            node.set_state(AssaultState::Fixed);
                        }
                        None
                    }
                }
            }
            // `sub_561140` не делает ничего, а узел в состоянии `6` до `act` и так не доходит: `tick` сперва спрашивает слот 7. `sub_5A7430` возвращает узел в `thinkFixed` внутри самого тика и собственного акта не имеет.
            AssaultState::Stopped | AssaultState::Interrupted => None,
            // Обработано выше, до диспетчера класса.
            AssaultState::LookRound => None,
        };
        self.finish_act(body, acted)
    }

    /// Состояния патрульного класса.
    fn act_patrol(
        &mut self,
        world: &mut dyn AiWorld,
        body: usize,
        state: PatrolState,
        sensed: &Sensed,
        from_base: bool,
    ) -> Option<Act> {
        let acted = match state {
            PatrolState::Attack => self.attack_chain(world, body, sensed, from_base),
            // Ходячая нога `thinkPatrol`: тот же `patrol_step`, что у листа: кадр либо ведёт тело к точке, либо доигрывает ход («мне некуда ходить!!!»).
            PatrolState::Patrol => {
                let walked = self.patrol_step(body, world);
                self.spent.insert(body);
                return walked.then_some(Act::Patrol { body });
            }
            // `sub_5A2B60`/`sub_5A30A0`: ходьба к клетке предмета (+80/+84) и хвост `sub_5B8460` на ней; «домой» у патруля — это thinkPatrol, а не Return2Base.
            PatrolState::WeaponSearch | PatrolState::WeaponTake => {
                let cell = match self.nodes.get(&body) {
                    Some(Node::Patrol(node)) => node.patrol_target(),
                    _ => None,
                };
                let Some(cell) = cell else {
                    // Оружия нигде нет: доигрываем ход.
                    self.spent.insert(body);
                    return Some(Act::GaveUp { body });
                };
                if world.body_hex(body) == Some(cell) {
                    let taken = world.take_weapon_at(body, cell);
                    if let Some(Node::Patrol(node)) = self.nodes.get_mut(&body) {
                        node.set_patrol_target(None);
                        node.set_state(PatrolState::Patrol);
                    }
                    return Some(Act::TakeWeapon { body, taken });
                }
                if world.patrol_walk(body, cell) {
                    return Some(Act::Patrol { body });
                }
                // Маршрута нет: к патрулю; следующий thinkPatrol переспросит гейт оружия.
                if let Some(Node::Patrol(node)) = self.nodes.get_mut(&body) {
                    node.set_patrol_target(None);
                    node.set_state(PatrolState::Patrol);
                }
                None
            }
            // `sub_5A2330` на точке сбора: тройня подбора + нормализация, затем thinkPatrol.
            PatrolState::ThingTake => {
                let cell = match self.nodes.get(&body) {
                    Some(Node::Patrol(node)) => node.patrol_target(),
                    _ => None,
                };
                match cell {
                    Some(cell) if world.body_hex(body) == Some(cell) => {
                        let taken = world.take_things_at(body, cell);
                        if let Some(Node::Patrol(node)) = self.nodes.get_mut(&body) {
                            node.set_patrol_target(None);
                            node.set_state(PatrolState::Patrol);
                        }
                        return Some(Act::TakeThings { body, taken });
                    }
                    Some(cell) => {
                        if world.patrol_walk(body, cell) {
                            return Some(Act::Patrol { body });
                        }
                        if let Some(Node::Patrol(node)) = self.nodes.get_mut(&body) {
                            node.set_patrol_target(None);
                            node.set_state(PatrolState::Patrol);
                        }
                        None
                    }
                    None => None,
                }
            }
            // `sub_5A0BB0`: в досягаемости `sub_5B4490(healer, patient)`; иначе подход к пациенту. Отказ мира снимает пациента и возвращает тело к патрулю.
            PatrolState::Cure => {
                let patient = self.nodes.get(&body).and_then(|node| match node {
                    Node::Patrol(node) => node.patient(),
                    _ => None,
                })?;
                let in_reach = world
                    .bodies_distance(body, patient)
                    .is_none_or(|d| d <= CURE_REACH);
                if in_reach {
                    if world.cure_ally(body, patient) {
                        if let Some(Node::Patrol(node)) = self.nodes.get_mut(&body) {
                            node.set_patient(None);
                            node.set_state(PatrolState::Patrol);
                        }
                        return Some(Act::Cure { body, patient });
                    }
                    return None;
                }
                let Some(hex) = world.body_hex(patient) else {
                    if let Some(Node::Patrol(node)) = self.nodes.get_mut(&body) {
                        node.set_patient(None);
                        node.set_state(PatrolState::Patrol);
                    }
                    return None;
                };
                if world.patrol_walk(body, hex) {
                    return Some(Act::Patrol { body });
                }
                // Подхода нет (`55CC20` ложь у движка): пациента снять, к патрулю.
                if let Some(Node::Patrol(node)) = self.nodes.get_mut(&body) {
                    node.set_patient(None);
                    node.set_state(PatrolState::Patrol);
                }
                None
            }
            // Нога `sub_5A1E80`: та же ходьба, но клетка — общая точка `+80/+84`.
            PatrolState::Pursuit => {
                let cell = match self.nodes.get(&body) {
                    Some(Node::Patrol(node)) => node.patrol_target(),
                    _ => None,
                };
                // Дошёл: поворот к месту, где видел врага (`sub_5A1E80`, ветка «стоим на клетке погони»).
                if cell.is_some() && world.body_hex(body) == cell {
                    let last = match self.nodes.get(&body) {
                        Some(Node::Patrol(node)) => node.last_enemy_seen(),
                        _ => None,
                    };
                    if let Some(hex) = last {
                        if world.turn_toward_hex(body, hex) {
                            return Some(Act::LookToward { body, hex });
                        }
                    }
                }
                match cell {
                    Some(cell) => {
                        if world.patrol_walk(body, cell) {
                            return Some(Act::Patrol { body });
                        }
                        // Пустой маршрут (к клетке врага не пройти — на ней стоит он сам): `sub_5A1E80` пишет в `+80/+84` СВОЮ клетку и держит фазу 2; следующий проход стоит «на клетке погони» и поворачивается к `+92/+96`. Порт делает этот поворот сразу.
                        let here = world.body_hex(body);
                        let last = match self.nodes.get_mut(&body) {
                            Some(Node::Patrol(node)) => {
                                node.set_patrol_target(here);
                                node.last_enemy_seen()
                            }
                            _ => None,
                        };
                        match last {
                            Some(hex) if world.turn_toward_hex(body, hex) => {
                                Some(Act::LookToward { body, hex })
                            }
                            _ => None,
                        }
                    }
                    None => None,
                }
            }
            PatrolState::Stopped => None,
        };
        self.finish_act(body, acted)
    }
}
