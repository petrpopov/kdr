//! Отряд игрока: состав, приём и исключение, порядок панели.

use crate::level::scene::*;

impl GameScene {
    /// Отряд в том виде, в каком он уезжает на следующую карту: состав из [`Self::squad`] плюс ЖИВАЯ поза каждого бойца, снятая с тела ([`Self::squad_body_indices`]).
    /// Поза нужна, потому что кнопки бега/приседа пишут в [`PopulationPlacement::gait`]/`stance`, а [`Self::squad`] пишется один раз на загрузке и полей позы не имеет: без снятия на новой карте поза бралась у конструктора тела («шаг / стоя», `sub_545720`) и бег выключался. В оригинале терять было нечего: `UsualLevelEnter` не пересоздаёт тела, а переставляет.
    /// Боец и его тело связаны НОМЕРОМ, а не порядком: номера ПЕРЕИСПОЛЬЗУЮТСЯ (`[ДИЗ 0x516EB7..0x516ECC]`), а [`Self::squad_body_indices`] идёт обходом реестра по возрастанию номера, поэтому парное `zip` двух списков сдвинуло бы позу завербованного с меньшим номером на соседа. Номер — [`crate::logic::squad::SquadMember::body`]; ставит его посадка карты ([`seat_bodies`], `PopulationAssembly::squad_member_bodies`) и вербовка (`ScriptWorld::squad_add`), переживает карту вместе с записью.
    #[must_use]
    pub(in crate::level::scene) fn carried_squad(&self) -> Squad {
        let mut squad = self.squad.clone();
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

    /// Сдать реестр держателю перед постройкой сцены назначения (протокол — [`super::entities`]). Путь перехода зовёт ПОСЛЕ `carried_squad` (позы снимаются с тел, пока сцена их видит); шов проверок — перед ручным `load_arriving`, который берёт реестр из держателя.
    /// ⛔ Сцена, УЖЕ сдавшая реестр (`entities_lent_out`), второй раз сдавать не должна: её поле — пустая заглушка, и перезапись держателя потеряла бы состояние перехода. На этом держится проверочный путь «переход построили, кадр-переносчик выброшен, переход зовут снова»: вторая аренда берёт реестр ПЕРВОГО прибытия — самое свежее состояние цепочки, как в живой игре, где сдавшая сцена тут же заменяется.
    pub(in crate::level::scene) fn stow_entities_for_arrival(&mut self) {
        if !self.entities_lent_out {
            crate::level::entities::stow(&mut self.entities);
            self.entities_lent_out = true;
        }
    }

    /// Обратная сторона сдачи: неудачная перезагрузка оставляет сцену жить на этой карте, реестр ей нужен обратно.
    pub(in crate::level::scene) fn entities_give_back(&mut self) {
        self.entities_lent_out = false;
        crate::level::entities::unstow(&mut self.entities);
    }

    /// Индексы отрядных тел слева направо. Метод `carried_bodies` и поле [`Incoming::carried_bodies`] упразднены: тела не возятся клонами, реестр живёт весь запуск ([`super::entities`]), а [`load_population`] снимает тела с живых записей по номерам [`SquadMember::body`]. Переживание ранений и добычи держит проверка `a_wound_and_a_picked_up_thing_survive_the_crossing`.
    /// `sub_5AF810`: маска отряда + ФИЛЬТР НОСИТЕЛЯ, как в оригинале.
    ///
    /// ```text
    /// 0x5AF842  push 0x3b0000 / push 4 / push 0x100 ; begin(0x100, 4, 0x3B0000) -- отряд
    /// 0x5AF890  call 0x515ee0                        ; чей носитель (*(C+0x118))
    /// 0x5AF897  test eax,eax / jne                   ; сидящий -- ПРОПУСТИТЬ
    /// ```
    ///
    /// Узел строит только ПЕШИХ: пассажир проходит маску (`0x20000` внутри `0x3B0000`), но отсекается фильтром носителя ВНУТРИ. У порта то же: [`Self::player_squad_people`] плюс «носителя нет» ([`Body::carrier`]). Следствие для поз ([`Self::carried_squad`]): поза СИДЯЩЕГО на новую карту не переезжает — это буква оригинала (`sub_5AF810` зовёт `sub_515EE0` на каждом теле до раскладки); сам пассажир переезжает записью реестра, поза у него на новой карте свежая. Тот же фильтр держит [`crate::logic::squad::Squad::form`] с [`crate::logic::squad::land`]: один отбор на оба конца переезда.
    /// Прежний строковый отбор (`section == People && team == "player"` через [`Self::bodies`]) пассажиров включал; поведение проверок не менялось, потому что маска вида `0x100` отсекает ровно то, что отсекала секция.
    pub(in crate::level::scene) fn squad_body_indices(&self) -> impl Iterator<Item = usize> + '_ {
        self.player_squad_people()
            .filter(|(number, _)| self.carrier_of(*number).is_none())
            .map(|(index, _)| index)
    }

    /// Отряд игрока — УЗКАЯ маска обхода `(0x100, 4, 0x3B0000)`, а не сравнение строки команды.
    /// `[ДИЗ 0x5C6792]` (приём в отряд, `sub_5C6780`): `push 0x3b0000; push esi; push 0x100`, выше `cmp esi, 4 / jne` — литеральная четвёрка. Та же тройка буква в букву стоит ещё у трёх узлов:
    ///
    /// ```text
    /// 0x528bf9  push 0x3b0000 / push 4 / push 0x100   ; sub_5287F0 -- рассылка отряду
    /// 0x589fa9  push 0x3b0000 / push 4 / push 0x100   ; sub_589E10 -- увольнение
    /// 0x5c6504  push 0x3b0000 / push 4 / push 0x100   ; sub_5C64B0 -- пускать ли в отряд
    /// ```
    ///
    /// `[ДАН]` маской `4` ходят тринадцать узлов пакета, и все — «отряд игрока».
    /// Отличия от прежнего `bodies().filter(team == "player")`:
    /// 1. `0x100` отсекает не-людей: машина или торговец с командой `player` (у порта выразимо, [`PopulationPlacement::team`] — строка) в отряд по маске не попадает — рассылка реплик и подсчёт мест считают ЛЮДЕЙ.
    /// 2. Берётся младший байт слова записи, а не строка: уволенный ([`registry::TEAM_CIVILIAN`]) выпадает сразу, потому что [`Registry::set_team`](registry::Registry::set_team) переписал ему байт, завербованный появляется. Строка `team` остаётся вторым хозяином.
    /// 3. Проверки «жив ли» здесь НЕТ, и у оригинала тоже: `[ДИЗ 0x5C6504..0x5C6577]` (`sub_5C64B0`) между шагом итератора и `++v3` не читает здоровья. ⚠️ Снятие держится на этом, а не на «мёртвых в реестре не бывает»: смерть снимает запись только по СОГЛАСИЮ стратегии гибели (`[ДИЗ 0x518C28]`, [`Self::retire_dead_body`]), а `FeralCarDeathStrategy` отвечает `0` (`[ДИЗ 0x582164: xor al,al]`), и такая сущность остаётся в реестре. Погибший ЧЕЛОВЕК не остаётся: его стратегия соглашается всегда ([`crate::logic::spawn_runtime::death_strategy_for`]).
    pub fn player_squad_people(&self) -> impl Iterator<Item = (usize, &PopulationPlacement)> + '_ {
        self.entities
            .walk(
                registry::KIND_PEOPLE,
                u32::from(registry::TEAM_PLAYER_SQUAD),
                registry::ANY_PLACE,
            )
            .map(|(number, entry)| (number, entry.payload().placement()))
    }

    /// Приём в отряд игрока — ОДНА дверь, правящая оба места разом.
    /// `[ДИЗ 0x5C678D..0x5C67D8]`: `PoL` зовёт `sub_5287F0(тело, 4)`, и тот кончается перезаписью младшего байта слова живой записи — `[ДИЗ 0x528A3E call 0x516670]` (старый байт), `[ДИЗ 0x528A46 call 0x515A30]` (`and [ecx+8], ~байт`), `[ДИЗ 0x528A50 call 0x518F80]` (`or [ecx+8], байт`). У оригинала сторона тела записана ровно в одном месте — в слове записи.
    /// У порта то же состояние лежит дважды: строкой [`PopulationPlacement::team`] и младшим байтом слова. Оба писателя стороны (`add_hero` `sub_5C62E0` и взлом робота `sub_567AD0`) правили только строку; безвредно, пока обходы идут широкой маской `0xFF`, но узкие маски по стороне отбирали бы завербованных и взломанных неверно.
    /// Тела нет в хранилище — не вербуется, не ошибка: оба вызывающих отказали бы раньше (обе двери пропускают только тело, выданное обходом, [`Self::body_by_sys_name`], гейт 2 `hack_attempt`). Возвращает, состоялась ли вербовка: `sub_5287F0` получает сущность из реестра и отказать не может, а у порта тела по номеру может не быть, и тихий выход был неотличим от успеха — [`Self::admit_into_player_squad`] выделял пустой слот.
    /// Дверь стирает и подкоманду: `[ДИЗ 0x528979] push 0; mov ecx, ebx; call 0x51F9E0` внутри `sub_5287F0` — единственный писатель контекста подкоманды с ненулевым аргументом — расстановка из `ai.txt` (`[ПСК 0x5526E0:130..143]`), а смена стороны контекст уничтожает всегда; у завербованного героя и взломанного дрона имя подкоманды (`"police"`, `"syndicate"`…) остаться не должно. Враждебности это не меняет: ключ стороны `4` у `sub_5767A0` — литерал `"player"` со стека ([`Self::hostile_between`]).
    pub(in crate::level::scene) fn recruit_into_player_squad(&mut self, number: usize) -> bool {
        let Some(placement) = self.try_body_mut(number) else {
            return false;
        };
        placement.team = squad::PLAYER_TEAM.to_owned();
        // `[ДИЗ 0x528979] sub_51F9E0(e, 0)` — контекст подкоманды стёрт.
        placement.subteam = String::new();
        self.entities.set_team(number, registry::TEAM_PLAYER_SQUAD);
        // ≙ `RobotIcons::onSpawnerEvent` (`sub_570D30`, событие 3 из `sub_5287F0` @ `[ДИЗ 0x528AC9]`): смена команды на маску `player` — ЕДИНСТВЕННЫЙ эмиттер списка `HackVehicleMgr`. Три гейта обработчика: `AsVehicle() != NULL` (слот 7, у людей NULL, `sub_4ED350`), `vehicle_size == robot` (`sub_517300`: слот 7 → `sub_5B23E0` → `cmp [ecx+0x34],1`) и маска команды РОВНО 4; люди и `tech` отсеиваются первыми двумя. Проверка «ещё нет в списке» — страховка порта от повторного события (у оригинала повтор невозможен: гейт 3 взлома отвечает «уже наш»).
        if let Some(placement) = self.try_body(number) {
            if placement.is_vehicle
                && placement.is_robot
                && !self.hack_vehicle_roster.contains(&number)
            {
                self.hack_vehicle_roster.push(number);
            }
        }
        true
    }

    /// Приём в отряд ЦЕЛИКОМ ≙ `sub_5C6780`: сначала «был ли отряд пуст», потом смена стороны, и только для пустого отряда — выделение новичка.
    /// `[ДИЗ 0x5C678D..0x5C67D8]`, вся функция:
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
    /// ⛔ Порядок несущий: `sub_5287F0` переписывает младший байт слова записи ([`Self::recruit_into_player_squad`]), то есть ПОСЛЕ него обход маской `4` уже выдаёт самого новичка и «отряд пуст» не бывает истинным. Сравнение начала с концом стоит выше `call 0x5287f0` на семьдесят с лишним байт.
    /// ⚠️ Второй писатель стороны `4` сюда не заходит, и это с оригинала: взлом робота `[ПСК 0x56FBF0]` зовёт `sub_5287F0(робот, 4)` напрямую, а выделяет `sub_56B0E0(mgr, робот, 0)` БЕЗУСЛОВНО и с другим третьим аргументом. Поэтому «пустой отряд» живёт у своего единственного узла, а [`Self::hack_body`] зовёт [`Self::recruit_into_player_squad`].
    /// Выделение — [`Self::select`] (порт `sub_56B0E0`) — идёт ТОЛЬКО за состоявшейся вербовкой: у оригинала между `call 0x5287f0` и `call 0x56b0e0` отказа быть не может, а у порта [`Self::recruit_into_player_squad`] по несуществующему номеру тихо выходит, и `sub_56B0E0` ставил бы выделение на пустой слот.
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
    /// Порядок обхода реестра, а не [`Self::squad`]`.members`: у члена отряда нет собственного гекса (`SquadMember` несёт через переход только то, что в его доке), а список размещений уровня — единственное, что связывает члена отряда с кликабельным телом в мире.
    #[must_use]
    pub(in crate::level::scene) fn squad_member_index(&self, slot: usize) -> Option<usize> {
        if slot == 0 {
            return None;
        }
        self.squad_panel_order().into_iter().nth(slot - 1)
    }

    /// ОДИН порядок отряда на панель и на цифровые клавиши. У оригинала это один список — `PersonIconMgr` (`GameScreen+0x9C`): панель рисует его строки, цифровой ряд (`sub_569D80`) индексирует их же. Порт держал два порядка (панель — [`Self::hud_state`], клавиши — порядок расстановки) и они разошлись, когда Джоб вступил и панель подняла хакера в голову: хакера пришлось звать двойкой.
    /// Правило порядка: сортировки нет, тело с именем прототипа `player` поднимается в голову (`[ДИЗ]` `0x56C489` + `0x517292`), остальные идут порядком обхода. Техника не попадает: `[ДИЗ]` `0x570C9E` спрашивает слот `AsHuman()` ДО команды, и у машины он `NULL`.
    /// «Порядок расстановки» теперь значит порядок НОМЕРОВ: [`Self::bodies`] обходит реестр по слотам (`[ДИЗ 0x513AF0]`), и после `disappear` + `spawnz` новый боец встаёт на место с освободившимся номером; `PersonIconMgr` у оригинала кормится тем же обходом. ОТСТУПЛЕНИЕ записано как шаг к оригиналу.
    /// Отбор «свой человек» — общая дверь [`Self::player_squad_people`] (маска `(0x100, 4, 0x3B0000)`): `[ДИЗ 0x570C9E]` спрашивает `AsHuman()` (вид `0x100`) ДО команды (`4`); маска вида заодно снимает прежнее `!is_vehicle`.
    /// У этого места есть имя в оригинале — `sub_56D520`, начальная сборка панели (`PersonIconMgr`): она чистит `GameScreen+0x9C` (`[ДИЗ 0x56D59A]`) и заполняет строки тем же обходом `[ДИЗ 0x56D5A5: push 0x3b0000; 0x56D5AA: push 4; 0x56D5AF: push 0x100]`, на каждое тело `sub_56C440`. Отдельного вызывающего у `sub_56D520` в порте нет: порядок панели — этот список.
    /// ⚠️ `is_gone` остаётся и НЕ то же условие, что снято у [`Self::player_squad_people`]: там у четырёх узлов (`sub_5287F0`, `sub_589E10`, `sub_5C64B0`, `sub_5C6780`) его нет, а про отбор `PersonIconMgr` по здоровью разведка молчит. Снимать, когда выяснится, как оригинал показывает портрет погибшего (состояние `_dead`, `off_6F2104`).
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

    /// Ворота три и четыре `sub_5C62E0`: есть ли место в отряде и старше ли игрок кандидата по званию. Возвращает ключ `str_res` отказа или `None`, если вербовка может идти.
    /// Место — `sub_5C64B0(candidate, 4)`, константы `[ДИЗ]`:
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
    /// «Такие же» — тела с ТЕМ ЖЕ байтом `+108`, а `+108` — отрицание колонки `cannot_dismiss` ([`PopulationPlacement::cannot_dismiss`]); `[ДАН]` `cannot_dismiss = yes` у одной строки из 166 — у `player`. На шипнутых данных предел 6: игрок плюс пять героев (игрок один в своей категории, так что у кандидата-героя «такие же» считает только героев; порог «всего >= 8» не срабатывает никогда) — как помнит владелец («максимум хакер + 5 бойцов») и как говорит `gqs_can_not_add_hero`.
    /// Звание — `sub_5C6800(player, candidate)` `[ПСК]`:
    ///
    /// ```text
    /// v3 = rank(кандидат);
    /// if (rank(игрок) >= v3) return 1;
    /// … str_res["gqs_cannot_add_hero_no_rank"] … return 0;
    /// ```
    ///
    /// `[ДАН]` в `people.txt` колонка `rank` равна `0` у всех 166 строк, так что ворота пока не отказывают никому; они здесь, потому что их считает оригинал, а звание поднимает акт `add_rank`, которого у порта пока нет.
    /// ⚠️ Прогон без тела игрока (отладочный `-level` без отряда): звание читать не у кого, ворота пропускают, а не отказывают ([`Self::player_body`]).
    pub(in crate::level::scene) fn join_refusal(
        &self,
        candidate_rank: i32,
        candidate_cannot_dismiss: bool,
    ) -> Option<&'static str> {
        let mut total = 0usize;
        let mut same_kind = 0usize;
        // Обход реестра маской `(0x100, 4, 0x3B0000)` — `[ДИЗ 0x5C6504]` `push 0x3b0000 / push 4 / push 0x100`, см. [`Self::player_squad_people`]. Счётчики прежние: `v3` растёт ДО любого отбора (`[ДИЗ 0x5C672D: inc ebx]`), `v2` — только у тел с тем же байтом `+108`.
        for (_, placement) in self.player_squad_people() {
            total += 1;
            if placement.cannot_dismiss == candidate_cannot_dismiss {
                same_kind += 1;
            }
        }
        // `cmovne ecx, edx`: категория НЕнулевая → 5. Байт `+108` = `!cannot_dismiss`, поэтому «ненулевая» читается как «бойца можно выгнать».
        let kind_limit = if candidate_cannot_dismiss {
            squad::SQUAD_LIMIT
        } else {
            squad::SQUAD_KIND_LIMIT
        };
        if same_kind >= kind_limit || total >= squad::SQUAD_LIMIT {
            return Some("gqs_can_not_add_hero");
        }
        let player_rank = self
            .player_body()
            .and_then(|index| self.try_body(index))
            .map(|placement| placement.rank);
        match player_rank {
            Some(rank) if rank < candidate_rank => Some("gqs_cannot_add_hero_no_rank"),
            _ => None,
        }
    }
}
