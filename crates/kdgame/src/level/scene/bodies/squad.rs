//! Отряд игрока: состав, приём и исключение, порядок панели.

use crate::level::scene::*;
use crate::logic::placement::PopulationPlacement;

impl GameScene {
    /// Отряд в том виде, в каком он уезжает на следующую карту: состав из [`World::squad`] плюс ЖИВАЯ поза каждого бойца, снятая с тела ([`Self::squad_body_indices`]).
    /// Поза нужна, потому что кнопки бега/приседа пишут в [`PopulationPlacement::gait`]/`stance`, а [`World::squad`] пишется один раз на загрузке и полей позы не имеет: без снятия на новой карте поза бралась у конструктора тела («шаг / стоя», `sub_545720`) и бег выключался. В оригинале терять было нечего: `UsualLevelEnter` не пересоздаёт тела, а переставляет.
    /// Боец и его тело связаны НОМЕРОМ, а не порядком: номера ПЕРЕИСПОЛЬЗУЮТСЯ (`{ДИЗ 0x516EB7..0x516ECC}`), а [`Self::squad_body_indices`] идёт обходом реестра по возрастанию номера, поэтому парное `zip` двух списков сдвинуло бы позу завербованного с меньшим номером на соседа. Номер — [`crate::logic::squad::SquadMember::body`]; ставит его посадка карты ([`seat_bodies`], `PopulationAssembly::squad_member_bodies`) и вербовка (`ScriptWorld::squad_add`), переживает карту вместе с записью.
    #[must_use]
    pub(in crate::level::scene) fn carried_squad(&self) -> Squad {
        let mut squad = self.world.squad.clone();
        // Сейв/мод может привести бойца прямо в реестр команды, минуя add_hero.
        // Сохраняем порядок известных бойцов, но везём фактический живой состав.
        let mut live: BTreeMap<_, _> = self
            .player_squad_people()
            .filter(|(_, body)| !body.is_gone())
            .collect();
        squad.members.retain_mut(|member| {
            if let Some(number) = member.body {
                live.get(&number)
                    .is_some_and(|body| body.sys_name == member.person)
                    && live.remove(&number).is_some()
            } else {
                // Скриптовое disappear не равно увольнению: такой боец остаётся
                // членом отряда. Если тело уже вернулось, привязываем его снова.
                if let Some((&number, _)) =
                    live.iter().find(|(_, body)| body.sys_name == member.person)
                {
                    live.remove(&number);
                    member.body = Some(number);
                }
                true
            }
        });
        squad
            .members
            .extend(live.into_iter().map(|(number, body)| squad::SquadMember {
                person: body.sys_name.clone(),
                label: String::new(),
                items: Vec::new(),
                gait: body.gait,
                stance: body.stance,
                body: Some(number),
            }));
        squad.adopt_poses(
            self.squad_body_indices()
                .map(|number| {
                    let placement = self.body(number);
                    (number, placement.gait, placement.stance)
                })
                .collect::<Vec<_>>(),
        );
        squad
    }

    /// Сдать реестр держателю перед постройкой сцены назначения (протокол — `super::entities`). Путь перехода зовёт ПОСЛЕ `carried_squad` (позы снимаются с тел, пока сцена их видит); шов проверок — перед ручным `open`, который берёт реестр из держателя.
    /// ⛔ Сцена, УЖЕ сдавшая реестр (`entities_lent_out`), второй раз сдавать не должна: её поле — пустая заглушка, и перезапись держателя потеряла бы состояние перехода. На этом держится проверочный путь «переход построили, кадр-переносчик выброшен, переход зовут снова»: вторая аренда берёт реестр ПЕРВОГО прибытия — самое свежее состояние цепочки, как в живой игре, где сдавшая сцена тут же заменяется.
    pub(in crate::level::scene) fn stow_entities_for_arrival(&mut self) {
        if !self.world.entities_lent_out {
            crate::level::scene::entities::stow_hack_roster(
                self.sighting.hack_vehicle_roster.clone(),
            );
            crate::level::scene::entities::stow(&mut self.world.entities);
            self.world.entities_lent_out = true;
        }
    }

    /// YOLO «Транспорт едет с отрядом»: список панелей взломанной техники, пришедший с прошлой карты ([`crate::level::scene::entities::take_hack_roster`]), оставляя только те номера, под которыми в реестре ещё лежит отрядный робот. Держатель опустошается всегда, чтобы устаревший список не дожил до следующего перехода.
    pub(in crate::level::scene) fn restore_hack_roster(&mut self) {
        let roster = crate::level::scene::entities::take_hack_roster();
        let kept: Vec<usize> = roster
            .into_iter()
            .filter(|&number| {
                self.world.entities.entry(number).is_some_and(|entry| {
                    entry.word().kind() == crate::logic::registry::KIND_VEHICLE
                        && entry.word().team() == crate::logic::registry::TEAM_PLAYER_SQUAD
                        && entry.payload().placement().is_robot
                })
            })
            .collect();
        if !kept.is_empty() {
            self.sighting.hack_vehicle_roster = kept;
        }
    }

    /// Обратная сторона сдачи: неудачная перезагрузка оставляет сцену жить на этой карте, реестр ей нужен обратно.
    pub(in crate::level::scene) fn entities_give_back(&mut self) {
        self.world.entities_lent_out = false;
        crate::level::scene::entities::unstow(&mut self.world.entities);
    }

    /// Индексы отрядных тел слева направо. `carried_bodies`/`Incoming::carried_bodies`
    /// упразднены: реестр живёт весь запуск (`super::entities`), [`load_population`] снимает тела
    /// по [`SquadMember::body`](crate::logic::squad::SquadMember::body) (проверка `a_wound_and_a_picked_up_thing_survive_the_crossing`).
    /// `sub_5AF810`: маска отряда + ФИЛЬТР НОСИТЕЛЯ:
    ///
    /// ```text
    /// 0x5AF842  push 0x3b0000 / push 4 / push 0x100 ; begin(0x100, 4, 0x3B0000) -- отряд
    /// 0x5AF890  call 0x515ee0                        ; чей носитель (*(C+0x118))
    /// 0x5AF897  test eax,eax / jne                   ; сидящий -- ПРОПУСТИТЬ
    /// ```
    ///
    /// Строит только ПЕШИХ: пассажир проходит маску (`0x20000` внутри `0x3B0000`), но отсекается
    /// фильтром носителя; у порта [`Self::player_squad_people`] плюс «носителя нет»
    /// ([`Body::carrier`]). Поза СИДЯЩЕГО на новую карту не переезжает ([`Self::carried_squad`]) —
    /// буква оригинала (`sub_5AF810` зовёт `sub_515EE0` на каждом теле); пассажир переезжает
    /// записью реестра. Тот же фильтр держат [`crate::logic::squad::Squad::form`] и
    /// [`crate::logic::squad::land`].
    pub(in crate::level::scene) fn squad_body_indices(&self) -> impl Iterator<Item = usize> + '_ {
        self.player_squad_people()
            .filter(|(number, _)| self.carrier_of(*number).is_none())
            .map(|(index, _)| index)
    }

    /// Отряд игрока — УЗКАЯ маска обхода `(0x100, 4, 0x3B0000)`, а не строка команды. `[ДИЗ
    /// 0x5C6792]` (приём в отряд, `sub_5C6780`): `push 0x3b0000; push esi; push 0x100`, выше `cmp
    /// esi, 4 / jne`. Та же тройка стоит ещё у трёх узлов:
    ///
    /// ```text
    /// 0x528bf9  push 0x3b0000 / push 4 / push 0x100   ; sub_5287F0 -- рассылка отряду
    /// 0x589fa9  push 0x3b0000 / push 4 / push 0x100   ; sub_589E10 -- увольнение
    /// 0x5c6504  push 0x3b0000 / push 4 / push 0x100   ; sub_5C64B0 -- пускать ли в отряд
    /// ```
    ///
    /// `{ДАН}` маской `4` ходят тринадцать узлов пакета, и все — «отряд игрока». Отличия от
    /// `bodies().filter(team == "player")`: `0x100` отсекает не-людей (машина/торговец с командой
    /// `player` в отряд не попадает); берётся младший байт слова записи
    /// ([`registry::TEAM_CIVILIAN`] у уволенного,
    /// [`Registry::set_team`](registry::Registry::set_team)), строка `team` — вторая хозяйка.
    /// Проверки «жив ли» нет и у оригинала: `{ДИЗ 0x5C6504..0x5C6577}` (`sub_5C64B0`) здоровья не
    /// читает. ⚠️ Смерть снимает запись только по СОГЛАСИЮ стратегии гибели (`{ДИЗ 0x518C28}`,
    /// `Self::retire_dead_body`): `FeralCarDeathStrategy` отвечает `0` (`[ДИЗ 0x582164: xor
    /// al,al]`) и остаётся в реестре, погибший ЧЕЛОВЕК — нет
    /// ([`crate::logic::spawn_runtime::death_strategy_for`]).
    pub fn player_squad_people(&self) -> impl Iterator<Item = (usize, &PopulationPlacement)> + '_ {
        self.world
            .entities
            .walk(
                registry::KIND_PEOPLE,
                u32::from(registry::TEAM_PLAYER_SQUAD),
                registry::ANY_PLACE,
            )
            .map(|(number, entry)| (number, entry.payload().placement()))
    }

    /// Приём в отряд игрока — ОДНА дверь, правящая оба места разом.
    /// `{ДИЗ 0x5C678D..0x5C67D8}`: `PoL` зовёт `sub_5287F0(тело, 4)`, и тот кончается перезаписью младшего байта слова живой записи — `{ДИЗ 0x528A3E call 0x516670}` (старый байт), `{ДИЗ 0x528A46 call 0x515A30}` (`and [ecx+8], ~байт`), `{ДИЗ 0x528A50 call 0x518F80}` (`or [ecx+8], байт`). У оригинала сторона тела записана ровно в одном месте — в слове записи.
    /// У порта то же состояние лежит дважды: строкой [`PopulationPlacement::team`] и младшим байтом слова. Оба писателя стороны (`add_hero` `sub_5C62E0` и взлом робота `sub_567AD0`) правили только строку; безвредно, пока обходы идут широкой маской `0xFF`, но узкие маски по стороне отбирали бы завербованных и взломанных неверно.
    /// Тела нет в хранилище — не вербуется, не ошибка: оба вызывающих отказали бы раньше (обе двери пропускают только тело, выданное обходом, [`Self::body_by_sys_name`], гейт 2 `hack_attempt`). Возвращает, состоялась ли вербовка: `sub_5287F0` получает сущность из реестра и отказать не может, а у порта тела по номеру может не быть, и тихий выход был неотличим от успеха — [`Self::admit_into_player_squad`] выделял пустой слот.
    /// Дверь стирает и подкоманду: `{ДИЗ 0x528979} push 0; mov ecx, ebx; call 0x51F9E0` внутри `sub_5287F0` — единственный писатель контекста подкоманды с ненулевым аргументом — расстановка из `ai.txt` (`{ПСК 0x5526E0:130..143}`), а смена стороны контекст уничтожает всегда; у завербованного героя и взломанного дрона имя подкоманды (`"police"`, `"syndicate"`…) остаться не должно. Враждебности это не меняет: ключ стороны `4` у `sub_5767A0` — литерал `"player"` со стека ([`Self::hostile_between`]).
    pub(in crate::level::scene) fn recruit_into_player_squad(&mut self, number: usize) -> bool {
        let Some(placement) = self.try_body_mut(number) else {
            return false;
        };
        let name = placement.sys_name.clone();
        placement.team = squad::PLAYER_TEAM.to_owned();
        // `{ДИЗ 0x528979} sub_51F9E0(e, 0)` — контекст подкоманды стёрт.
        placement.subteam = String::new();
        // {ДИЗ 0x528AC9} `sub_54B1B0(3, {тело, 1})` (то же событие 3, что слушает `RobotIcons` ниже; (`sub_556470`, ветка 3 с байтом 1 → `sub_5C2250` → `sub_5CFEB0`) — событие 9 словаря задач: перешедший к игроку выбывает из `eliminate`, как убитый. Без этого взломанные роботы Синдиката навсегда держали `eliminate(syndicate,hide_fact)` ВЗ, и эпизод 1 не кончался. Через очередь: сюда заходят и из актов, изнутри `runtime::with`.
        self.world
            .script_eliminate_queue
            .push(EliminateEvent::JoinedPlayer {
                entity: number,
                name,
            });
        self.world
            .entities
            .set_team(number, registry::TEAM_PLAYER_SQUAD);
        // ≙ `RobotIcons::onSpawnerEvent` (`sub_570D30`, событие 3 из `sub_5287F0` @ `{ДИЗ 0x528AC9}`): смена команды на маску `player` — ЕДИНСТВЕННЫЙ эмиттер списка `HackVehicleMgr`. Три гейта обработчика: `AsVehicle() != NULL` (слот 7, у людей NULL, `sub_4ED350`), `vehicle_size == robot` (`sub_517300`: слот 7 → `sub_5B23E0` → `cmp [ecx+0x34],1`) и маска команды РОВНО 4; люди и `tech` отсеиваются первыми двумя. Проверка «ещё нет в списке» — страховка порта от повторного события (у оригинала повтор невозможен: гейт 3 взлома отвечает «уже наш»).
        if let Some(placement) = self.try_body(number) {
            if placement.is_vehicle
                && placement.is_robot
                && !self.sighting.hack_vehicle_roster.contains(&number)
            {
                self.sighting.hack_vehicle_roster.push(number);
            }
        }
        true
    }

    /// Приём в отряд ЦЕЛИКОМ ≙ `sub_5C6780`: «был ли отряд пуст» → смена стороны → выделение
    /// новичка только для пустого отряда. `{ДИЗ 0x5C678D..0x5C67D8}`, вся функция:
    ///
    /// ```text
    /// 0x5c678d  cmp  esi, 4                ; новая сторона -- отряд игрока?
    /// 0x5c6792  push 0x3b0000 / push esi / push 0x100
    /// 0x5c67a8  call 0x5205f0              ; begin(0x100, 4, 0x3B0000)
    /// 0x5c67b6  call 0x5206f0              ; end
    /// 0x5c67bd  cmp  ecx,[eax+0xc]         ; текущий  == конец  и
    /// 0x5c67c8  cmp  ecx,[eax+0x10]        ; граница  == конец  -> отряд ПУСТ
    /// 0x5c67d8  call 0x5287f0              ; ...и ТОЛЬКО ПОТОМ смена стороны
    /// 0x5c67e5  call 0x56b0e0              ; был пуст -> новичок становится выделенным
    /// ```
    ///
    /// ⛔ Порядок несущий: сравнение начала с концом стоит выше `call 0x5287f0` на 70+ байт, а
    /// `sub_5287F0` переписывает младший байт записи ([`Self::recruit_into_player_squad`]), после
    /// него обход маской `4` выдаёт самого новичка, и «отряд пуст» не бывает истинным. ⚠️ Второй
    /// писатель стороны `4` сюда не заходит (так и у оригинала): взлом робота `{ПСК 0x56FBF0}`
    /// зовёт `sub_5287F0(робот, 4)` напрямую, выделяя `sub_56B0E0(mgr, робот, 0)` безусловно
    /// ([`Self::hack_body`] зовёт [`Self::recruit_into_player_squad`]). Выделение [`Self::select`]
    /// (`sub_56B0E0`, `call 0x56b0e0` после `call 0x5287f0`) — только за состоявшейся вербовкой,
    /// иначе `sub_56B0E0` ставил бы выделение на пустой слот: у порта вербовка по несуществующему
    /// номеру тихо выходит.
    pub(in crate::level::scene) fn admit_into_player_squad(&mut self, number: usize) {
        let squad_was_empty = self.player_squad_people().next().is_none();
        if !self.recruit_into_player_squad(number) {
            return;
        }
        if squad_was_empty {
            self.select(number);
        }
    }

    /// Расстояние по прямой, в мировых единицах, от [`Self::body`]`(index)` до ближайшего ДРУГОГО размещения — замер «расстояние между выделенным телом и ближайшим соседом» (отладка наложения персонажей). `None`, только если `index` вне диапазона или тело на уровне единственное.
    #[must_use]
    pub(in crate::level::scene) fn nearest_neighbor_distance(&self, index: usize) -> Option<f32> {
        let target = self.try_body(index)?.position;
        self.bodies()
            .filter(|&(other, _)| other != index)
            .map(|(_, placement)| {
                let [dx, dy, dz] = [
                    placement.position[0] - target[0],
                    placement.position[1] - target[1],
                    placement.position[2] - target[2],
                ];
                (dx * dx + dy * dy + dz * dz).sqrt()
            })
            .fold(None, |nearest: Option<f32>, distance| {
                Some(nearest.map_or(distance, |current| current.min(distance)))
            })
    }

    /// Номер сущности `slot`-го (с 1) тела команды игрока в порядке обхода — поиск для [`Self::select_squad_slot`]. `None` при `slot == 0` или слоте за числом таких тел.
    /// Порядок обхода реестра, а не [`World::squad`]`.members`: у члена отряда нет собственного гекса (`SquadMember` несёт через переход только то, что в его доке), а список размещений уровня — единственное, что связывает члена отряда с кликабельным телом в мире.
    #[must_use]
    pub(in crate::level::scene) fn squad_member_index(&self, slot: usize) -> Option<usize> {
        if slot == 0 {
            return None;
        }
        self.squad_panel_order().into_iter().nth(slot - 1)
    }

    /// ОДИН порядок отряда на панель и цифровые клавиши: у оригинала один список `PersonIconMgr`
    /// (`GameScreen+0x9C`), панель рисует его строки, цифровой ряд (`sub_569D80`) индексирует их
    /// же. Сортировки нет: тело с прототипом `player` поднимается в голову (`{ДИЗ}` `0x56C489` +
    /// `0x517292`), остальные — порядком НОМЕРОВ ([`Self::bodies`] обходит реестр по слотам, `[ДИЗ
    /// 0x513AF0]`). Техника не попадает: `{ДИЗ}` `0x570C9E` (`{ДИЗ 0x570C9E}`) спрашивает
    /// `AsHuman()` ДО команды, у машины он `NULL`; отбор — [`Self::player_squad_people`].
    /// Начальная сборка панели — `sub_56D520` (имя этого места в оригинале): чистит
    /// `GameScreen+0x9C` (`{ДИЗ 0x56D59A}`), заполняет тем же обходом `[ДИЗ 0x56D5A5: push
    /// 0x3b0000; 0x56D5AA: push 4; 0x56D5AF: push 0x100]`, на тело `sub_56C440`; отдельного
    /// вызывающего у `sub_56D520` в порте нет. ⚠️ `is_gone` остаётся и не то же, что у
    /// [`Self::player_squad_people`] (там у `sub_5287F0`, `sub_589E10`, `sub_5C64B0`, `sub_5C6780`
    /// его нет): снять, когда выяснится показ портрета погибшего (`_dead`, `off_6F2104`).
    pub(in crate::level::scene) fn squad_panel_order(&self) -> Vec<usize> {
        self.player_squad_people()
            .filter(|&(index, _)| !self.is_gone(index))
            .fold(Vec::new(), |mut rows, (index, placement)| {
                if placement.sys_name == squad::PLAYER_TEAM {
                    rows.insert(0, index);
                } else {
                    rows.push(index);
                }
                rows
            })
    }

    /// Ворота три и четыре `sub_5C62E0`: есть ли место в отряде и старше ли игрок кандидата по
    /// званию; возвращает ключ `str_res` отказа или `None`. Место — `sub_5C64B0(candidate, 4)`,
    /// константы `{ДИЗ}`:
    ///
    /// ```text
    /// 0x5C6517  push 0x100                ; маска 256 — обход сущностей команды игрока
    /// 0x5C672D  inc  ebx                  ; «всего» растёт ДО любого фильтра ⇒ игрок в него входит
    /// 0x5C656D  mov  ecx, 8               ; предел «всего»
    /// 0x5C6572  mov  edx, 5               ; предел «таких же»
    /// 0x5C6577  cmovne ecx, edx           ; +108 != 0 -> 5
    /// 0x5C657A  cmp  esi, ecx ; jge       ; «таких же» >= предела  -> отказ
    /// 0x5C657E  cmp  ebx, 8   ; jl        ; «всего»    >= 8        -> отказ
    /// ```
    ///
    /// «Такие же» — тела с ТЕМ ЖЕ байтом `+108` = отрицание `cannot_dismiss`
    /// ([`PopulationPlacement::cannot_dismiss`]; `{ДАН}` `yes` лишь у `player`): на поставленных
    /// данных предел 6 — игрок плюс пять героев, «всего >= 8» не срабатывает
    /// (`gqs_can_not_add_hero`). Звание — `sub_5C6800(player, candidate)` `{ПСК}`:
    ///
    /// ```text
    /// v3 = rank(кандидат);
    /// if (rank(игрок) >= v3) return 1;
    /// … str_res["gqs_cannot_add_hero_no_rank"] … return 0;
    /// ```
    ///
    /// `{ДАН}` `rank` в `people.txt` = `0` у всех 166 строк: ворота пока никому не отказывают
    /// (звание поднимает акт `add_rank`, которого у порта нет). ⚠️ Без тела игрока (`-level` без
    /// отряда) ворота пропускают ([`Self::player_body`]).
    pub(in crate::level::scene) fn join_refusal(
        &self,
        candidate: &str,
        candidate_rank: i32,
        candidate_cannot_dismiss: bool,
    ) -> Option<&'static str> {
        let mut total = 0usize;
        let mut dismissible = 0usize;
        // Обход реестра маской `(0x100, 4, 0x3B0000)` — `{ДИЗ 0x5C6504}` `push 0x3b0000 / push 4 / push 0x100`, см. [`Self::player_squad_people`]. Счётчики прежние: `v3` растёт ДО любого отбора (`{ДИЗ 0x5C672D: inc ebx}`), `v2` — только у тел с тем же байтом `+108`.
        for (_, placement) in self.player_squad_people() {
            total += 1;
            if !placement.cannot_dismiss {
                dismissible += 1;
            }
        }
        // {РЕШ YOLO «Отряд больше шести»} предел «5 на категорию» и «всего 8» заменяются одним: не больше, чем героев в игре ([`squad::YOLO_SQUAD_MAX`]). Без опции — оригинал, ниже.
        if self.big_squad() {
            if total >= squad::YOLO_SQUAD_MAX {
                return Some("gqs_can_not_add_hero");
            }
            return self.rank_refusal(candidate_rank);
        }
        // Выключатель не увольняет уже принятых. Но из шести (в том числе после
        // увольнения лишних) снова сделать семь обычным наймом нельзя.
        // Штатное исключение — неувольняемые сюжетные гости ВЗ в обычном отряде.
        let mission_guest = candidate_cannot_dismiss
            && matches!(candidate, "mortimer" | "morgan")
            && self.level.assets.game() == crate::core::game_dir::GameKind::PowerOfLaw;
        if total >= squad::SQUAD_LIMIT
            || dismissible > squad::SQUAD_KIND_LIMIT
            || (!mission_guest
                && (total >= squad::NORMAL_RECRUIT_LIMIT || dismissible >= squad::SQUAD_KIND_LIMIT))
        {
            return Some("gqs_can_not_add_hero");
        }
        self.rank_refusal(candidate_rank)
    }

    /// Ворота четыре `sub_5C6800`: звание игрока ниже звания кандидата. Общая часть оригинала и ветки YOLO.
    fn rank_refusal(&self, candidate_rank: i32) -> Option<&'static str> {
        let player_rank = self
            .player_body()
            .and_then(|index| self.try_body(index))
            .map(|placement| placement.rank);
        match player_rank {
            Some(rank) if rank < candidate_rank => Some("gqs_cannot_add_hero_no_rank"),
            _ => None,
        }
    }

    /// Включена ли YOLO-опция «Отряд больше шести» ([`crate::core::config::BIG_SQUAD_KEY`], нужен и общий YOLO mode).
    pub(in crate::level::scene) fn big_squad(&self) -> bool {
        crate::core::yolo::flag(crate::core::config::BIG_SQUAD_KEY)
    }

    /// Уже принятый большой отряд продолжает работать независимо от разрешения вербовки.
    pub(in crate::level::scene) fn supports_large_squad(&self) -> bool {
        self.big_squad()
            || self
                .player_squad_people()
                .filter(|(_, body)| !body.is_gone())
                .nth(squad::NORMAL_RECRUIT_LIMIT)
                .is_some()
    }

    /// Клавиши `squad_columns_show` («+») и `squad_columns_hide` («−»): показать или свернуть столбики аватарок.
    pub(in crate::level::scene) fn set_squad_columns_folded(&mut self, folded: bool) {
        if !self.supports_large_squad() {
            return;
        }
        if let Some(hud) = self.ui.hud.as_mut() {
            hud.set_columns_folded(folded);
            eprintln!(
                "kdrport level {}: столбики аватарок сверх шести {}",
                self.level.name,
                if folded {
                    "свёрнуты"
                } else {
                    "показаны"
                }
            );
        }
    }
}
