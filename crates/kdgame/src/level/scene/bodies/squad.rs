//! Отряд игрока: состав, приём и исключение, порядок панели.

use crate::level::scene::*;

impl GameScene {
    /// Отряд В ТОМ ВИДЕ, в каком он уезжает на следующую карту: состав из [`Self::squad`] плюс
    /// ЖИВАЯ поза каждого бойца, снятая с тела ([`Self::squad_body_indices`]).
    ///
    /// ⛔ Живой дефект 2026-08-16 (владелец, три перехода подряд): «перешёл на уровень — выключился
    /// бег». [`Self::squad`] пишется один раз, на загрузке, и полей позы в нём до этого не было
    /// вовсе — а кнопки бега/приседа пишут в [`PopulationPlacement::gait`]/`stance`. Так что
    /// уезжал состав без позы, а на той стороне поза бралась у конструктора тела («шаг / стоя»,
    /// `sub_545720`). В оригинале терять было НЕЧЕГО: `UsualLevelEnter` не пересоздаёт тела, он их
    /// только переставляет.
    ///
    /// **`R4a2`: боец и его тело связаны НОМЕРОМ, а не порядком.** До этой задачи здесь стоял
    /// `zip` двух списков, и держался он на том, что список тел только рос: боец, вступивший
    /// позже, оказывался и в хвосте тел, и в хвосте [`Squad::members`]. С `R4a1` номера
    /// ПЕРЕИСПОЛЬЗУЮТСЯ (`[ДИЗ 0x516EB7..0x516ECC]`), а [`Self::squad_body_indices`] идёт обходом
    /// реестра, то есть по возрастанию номера, — завербованный с меньшим номером выдавался бы
    /// раньше стартового бойца, и позы уехали бы на соседа.
    ///
    /// Номер бойца — [`crate::logic::squad::SquadMember::body`]; ставит его посадка карты
    /// ([`seat_bodies`], через `PopulationAssembly::squad_member_bodies`) и вербовка
    /// (`ScriptWorld::squad_add`). С `R8` номер переживает карту вместе с записью.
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

    /// **`R8`: сдать реестр держателю перед постройкой сцены назначения** — протокол целиком в
    /// [`super::entities`]. Путь перехода зовёт ПОСЛЕ `carried_squad` (позы снимаются с тел, пока
    /// сцена их ещё видит); шов проверок зовёт перед ручным `load_arriving`, потому что тот берёт
    /// реестр из держателя.
    ///
    /// ⛔ Сцена, УЖЕ сдавшая реестр (`entities_lent_out`), второй раз сдавать не должна: её поле —
    /// пустая заглушка, и перезапись держателя потеряла бы состояние перехода. Проверочный путь
    /// «клик по «да» построил прибытие, кадр-переносчик выброшен, и тот же переход зовут ещё раз
    /// внутренним вызовом» опирается на это: вторая аренда берёт из держателя реестр ПЕРВОГО
    /// прибытия — самое свежее состояние цепочки, как в живой игре. В самой игре сцена, сдавшая
    /// реестр, немедленно заменяется, и второго перехода у неё не бывает.
    pub(in crate::level::scene) fn stow_entities_for_arrival(&mut self) {
        if !self.entities_lent_out {
            crate::level::entities::stow(&mut self.entities);
            self.entities_lent_out = true;
        }
    }

    /// Обратная сторона сдачи: неудачная перезагрузка — сцена остаётся жить на этой карте, и
    /// реестр ей нужен обратно.
    pub(in crate::level::scene) fn entities_give_back(&mut self) {
        self.entities_lent_out = false;
        crate::level::entities::unstow(&mut self.entities);
    }

    /// ⛔ **`R8`: метод `carried_bodies` УПРАЗДНЁН вместе с полем
    /// [`Incoming::carried_bodies`].** Тела отряда больше не возятся клонами: реестр живёт весь
    /// запуск ([`super::entities`]), и [`load_population`] снимает тела с живых записей по
    /// номерам [`SquadMember::body`] — там же разбор. Переживание ранений и добычи держит отныне
    /// проверка `a_wound_and_a_picked_up_thing_survive_the_crossing`.
    ///
    /// Индексы отрядных тел, слева направо. До `R9` это был ДОСЛОВНО фильтр
    /// [`crate::logic::squad::Squad::form`] (`section == People && team == "player"`) — та же
    /// половина, по которой [`crate::logic::squad::land`] раздаёт гексы, «один фильтр на оба
    /// конца переезда». С `R9` список УЖЕ его (маска вида плюс «носителя нет», разбор ниже):
    /// пассажир из списка выпадает, и его поза на переезд не снимается вовсе — сдвинуть её на
    /// соседа по-прежнему негде, а связь «боец ↔ тело» держит номер ([`SquadMember::body`]).
    /// **`R9` (`sub_5AF810`): маска отряда + ФИЛЬТР НОСИТЕЛЯ, как в оригинале.**
    ///
    /// ```text
    /// 0x5AF842  push 0x3b0000 / push 4 / push 0x100 ; begin(0x100, 4, 0x3B0000) -- отряд
    /// 0x5AF890  call 0x515ee0                        ; чей носитель (*(C+0x118))
    /// 0x5AF897  test eax,eax / jne                   ; сидящий -- ПРОПУСТИТЬ
    /// ```
    ///
    /// То есть узел строит только ПЕШИХ: пассажир проходит маску (`0x20000` внутри
    /// `0x3B0000`), но отсекается фильтром носителя ВНУТРИ. У порта то же:
    /// [`Self::player_squad_people`] плюс «носителя нет» ([`Body::carrier`]).
    ///
    /// ⚠️ Следствие для поз ([`Self::carried_squad`]): поза СИДЯЩЕГО на новую карту не
    /// переезжает — она снимается только с пеших. Это буква оригинала (`sub_5AF810` зовёт
    /// `sub_515EE0` на каждом теле до раскладки), а не решение порта; сам пассажир при этом
    /// переезжает записью реестра (`R8`), поза же у него на карте назначения свежая. См.
    ///
    /// ⚠️ Прежний отбор был строковым (`section == People && team == "player"` через
    /// [`Self::bodies`]) и пассажиров ВКЛЮЧАЛ; наблюдаемое поведение проверок не меняется —
    /// проверки этого списка не водят пассажиров через переход, а маска вида `0x100`
    /// отсекает ровно то, что отсекала секция.
    pub(in crate::level::scene) fn squad_body_indices(&self) -> impl Iterator<Item = usize> + '_ {
        self.player_squad_people()
            .filter(|(number, _)| self.carrier_of(*number).is_none())
            .map(|(index, _)| index)
    }

    /// **`R5`: отряд игрока — это УЗКАЯ маска обхода `(0x100, 4, 0x3B0000)`, а не сравнение
    /// строки команды.**
    ///
    /// `[ДИЗ 0x5C6792]` (приём в отряд, `sub_5C6780`) — `push 0x3b0000; push esi; push 0x100`, где
    /// `esi = a2` и выше стоит `cmp esi, 4 / jne`, то есть литеральная четвёрка. Та же тройка
    /// стоит буквой в букву ещё у трёх узлов этой задачи:
    ///
    /// ```text
    /// 0x528bf9  push 0x3b0000 / push 4 / push 0x100   ; sub_5287F0 -- рассылка отряду
    /// 0x589fa9  push 0x3b0000 / push 4 / push 0x100   ; sub_589E10 -- увольнение
    /// 0x5c6504  push 0x3b0000 / push 4 / push 0x100   ; sub_5C64B0 -- пускать ли в отряд
    /// ```
    ///
    /// `[ДАН]` `docs/audit/2026-08-22-registry-03-callers-b.md` §3: маской `4` в одном только
    /// пакете Б ходят ТРИНАДЦАТЬ узлов, и все тринадцать — «отряд игрока».
    ///
    /// # Чем это отличается от прежнего `bodies().filter(team == "player")`
    ///
    /// 1. **`0x100` отсекает не-людей.** Машина или торговец с командой `player` (у порта такое
    ///    выразимо: [`PopulationPlacement::team`] — строка, и её носит любая секция) в отряд по
    ///    маске оригинала не попадает. Это правка поведения, и она названа вслух: рассылка реплик
    ///    и подсчёт мест в отряде считают ЛЮДЕЙ.
    /// 2. **Младший байт слова записи, а не строка.** Уволенный
    ///    ([`registry::TEAM_CIVILIAN`]) выпадает отсюда мгновенно, потому что
    ///    [`Registry::set_team`](registry::Registry::set_team) переписал ему байт; завербованный —
    ///    появляется. Строка `team` при этом остаётся вторым хозяином, и веха `R` её не сносит.
    /// 3. **Проверки «а живо ли тело» здесь НЕТ, и это не упущение.** Ни у одного из четырёх
    ///    узлов оригинала её нет тоже: `[ДИЗ 0x5C6504..0x5C6577]` (`sub_5C64B0`) между шагом
    ///    итератора и `++v3` не читает ни здоровья, ни чего-либо ещё.
    ///
    ///    ⚠️ Снятие держится на этом, а НЕ на «мёртвых в реестре не бывает»: смерть снимает
    ///    запись только при СОГЛАСИИ стратегии гибели (`[ДИЗ 0x518C28]`,
    ///    [`Self::retire_dead_body`]), а `FeralCarDeathStrategy` отвечает `0`
    ///    (`[ДИЗ 0x582164: xor al,al]`), и такая сущность после гибели в реестре остаётся.
    ///    Задачей `R4c` не стало ровно одного случая — погибшего ЧЕЛОВЕКА, у которого стратегия
    ///    соглашается всегда ([`crate::logic::spawn_runtime::death_strategy_for`]).
    pub fn player_squad_people(&self) -> impl Iterator<Item = (usize, &PopulationPlacement)> + '_ {
        self.entities
            .walk(
                registry::KIND_PEOPLE,
                u32::from(registry::TEAM_PLAYER_SQUAD),
                registry::ANY_PLACE,
            )
            .map(|(number, entry)| (number, entry.payload().placement()))
    }

    /// **`R4a1b`: приём в отряд игрока — ОДНА дверь, и она правит оба места разом.**
    ///
    /// `[ДИЗ 0x5C678D..0x5C67D8]` `PoL` зовёт `sub_5287F0(тело, 4)`, а тот кончается перезаписью
    /// младшего байта слова живой записи — `[ДИЗ 0x528A3E call 0x516670]` (старый байт),
    /// `[ДИЗ 0x528A46 call 0x515A30]` (`and [ecx+8], ~байт`), `[ДИЗ 0x528A50 call 0x518F80]`
    /// (`or [ecx+8], байт`). То есть у оригинала сторона тела записана ровно в одном месте — в
    /// слове записи, — и приём в отряд её ПЕРЕПИСЫВАЕТ.
    ///
    /// У порта то же состояние лежит дважды: строкой в [`PopulationPlacement::team`] и младшим
    /// байтом слова записи. Оба писателя стороны (`add_hero` `sub_5C62E0` и взлом робота
    /// `sub_567AD0`) правили только строку, а слово оставляли прежним — сегодня безвредно, потому
    /// что все обходы порта идут широкой маской `0xFF`, но `R5`–`R9` вносят узкие маски по
    /// стороне, и тогда каждый завербованный и каждый взломанный отбирался бы неверно.
    ///
    /// Тело, которого нет в хранилище, не вербуется и не считается ошибкой: оба вызывающих уже
    /// отказали бы такому раньше. Запись реестра при этом обязана быть — обе двери пропускают
    /// только тело, которое выдал обход ([`Self::body_by_sys_name`], гейт 2 `hack_attempt`).
    ///
    /// **`R5f`: отвечает, состоялась ли вербовка.** У оригинала `sub_5287F0` получает сущность
    /// из реестра и отказать не может; у порта тела по номеру может не быть, и тихий выход раньше
    /// был неотличим от успеха — [`Self::admit_into_player_squad`] выделял пустой слот.
    ///
    /// **(а): дверь стирает и подкоманду** — ≙ `[ДИЗ 0x528979] push 0; mov ecx, ebx;
    /// call 0x51F9E0` внутри `sub_5287F0`: единственный писатель контекста подкоманды с ненулевым
    /// аргументом — расстановка из `ai.txt` (`[ПСК 0x5526E0:130..143]`), а смена стороны контекст
    /// уничтожает всегда. Поэтому у завербованного героя и у взломанного дрона имя подкоманды
    /// (`"police"`, `"syndicate"`…) остаться не должно. Враждебности это не меняет: ключ стороны
    /// `4` у `sub_5767A0` — литерал `"player"` со стека, не подкоманда ([`Self::hostile_between`]).
    pub(in crate::level::scene) fn recruit_into_player_squad(&mut self, number: usize) -> bool {
        let Some(placement) = self.try_body_mut(number) else {
            return false;
        };
        placement.team = squad::PLAYER_TEAM.to_owned();
        // `[ДИЗ 0x528979] sub_51F9E0(e, 0)` — контекст подкоманды стёрт.
        placement.subteam = String::new();
        self.entities.set_team(number, registry::TEAM_PLAYER_SQUAD);
        // W5c ≙ `RobotIcons::onSpawnerEvent` (`sub_570D30`, событие 3 из `sub_5287F0`
        // @ `[ДИЗ 0x528AC9]`): смена команды на маску `player` — ЕДИНСТВЕННЫЙ эмиттер
        // списка `HackVehicleMgr`. Три гейта обработчика: `AsVehicle() != NULL` (слот 7 —
        // у людей NULL, `sub_4ED350`), `vehicle_size == robot` (`sub_517300`: слот 7 →
        // `sub_5B23E0` → `cmp [ecx+0x34],1`) и маска команды РОВНО 4. Люди и `tech`
        // отсеиваются первыми двумя — как в оригинале, без отдельной ветки. Проверка
        // «ещё нет в списке» — страховка порта от повторного события (у оригинала
        // повтор невозможен: гейт 3 взлома отвечает «уже наш»).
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

    /// **`R5.4` ≙ `sub_5C6780`** — приём в отряд ЦЕЛИКОМ: сначала «а был ли отряд пуст», потом
    /// смена стороны, и только для пустого отряда — выделение новичка.
    ///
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
    /// ⛔ **Порядок здесь несущий, а не стилистический.** `sub_5287F0` переписывает младший байт
    /// слова живой записи ([`Self::recruit_into_player_squad`]), то есть ПОСЛЕ него обход маской
    /// `4` уже выдаёт самого новичка — и «отряд пуст» не бывает истинным никогда. Замер «до»
    /// снят с оригинала буквально: сравнение начала с концом стоит выше `call 0x5287f0` на
    /// семьдесят с лишним байт.
    ///
    /// ⚠️ **Второй писатель стороны `4` сюда НЕ заходит, и это тоже с оригинала.** Взлом робота
    /// `[ПСК 0x56FBF0]` зовёт `sub_5287F0(робот, 4)` напрямую, а выделяет его
    /// `sub_56B0E0(mgr, робот, 0)` — БЕЗУСЛОВНО и с другим третьим аргументом. Поэтому «пустой
    /// отряд» живёт здесь, у своего единственного узла, а [`Self::hack_body`] продолжает
    /// звать [`Self::recruit_into_player_squad`].
    ///
    /// Выделение идёт через [`Self::select`] — порт `sub_56B0E0`, разбор в его собственном доке.
    /// **`R5f`: выделение идёт ТОЛЬКО за состоявшейся вербовкой.** У оригинала между
    /// `call 0x5287f0` и `call 0x56b0e0` отказа быть не может — сущность пришла из реестра; у
    /// порта [`Self::recruit_into_player_squad`] по несуществующему номеру тихо выходит, и тогда
    /// `sub_56B0E0` ставил бы выделение на пустой слот.
    pub(in crate::level::scene) fn admit_into_player_squad(&mut self, number: usize) {
        let squad_was_empty = self.player_squad_people().next().is_none();
        if !self.recruit_into_player_squad(number) {
            return;
        }
        if squad_was_empty {
            self.select(number);
        }
    }

    /// The straight-line distance, in world units, from [`Self::body`]`(index)`
    /// to the nearest OTHER placement -- the exact measurement
    /// `docs/bugs/2026-08-01-overlapping-characters.md`'s closing checklist asks for
    /// ("расстояние между выделенным телом и ближайшим соседом"). `None` only when `index` is out
    /// of range or this is the only body on the level.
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

    /// The entity number of the `slot`-th (1-based) player-team body, in
    /// walk order -- [`Self::select_squad_slot`]'s own lookup. `None` for `slot == 0` or a
    /// slot past however many player-team bodies this level actually placed.
    ///
    /// Ordering by the registry walk rather than [`Self::squad`]`.members` is a
    /// deliberate choice: the latter has no `hex` of its own to select BY at all (`SquadMember`'s
    /// own doc lists exactly what a squad member carries across a level transition, and a
    /// position/hex is not part of it) -- this level's OWN placement list is the only thing this
    /// scene holds that ties a squad member to a clickable, world-positioned body.
    #[must_use]
    pub(in crate::level::scene) fn squad_member_index(&self, slot: usize) -> Option<usize> {
        if slot == 0 {
            return None;
        }
        self.squad_panel_order().into_iter().nth(slot - 1)
    }

    /// **V1c: ОДИН порядок отряда на панель и на цифровые клавиши.**
    ///
    /// У оригинала это буквально один список — `PersonIconMgr` (`GameScreen+0x9C`): панель рисует
    /// его строки, а цифровой ряд (`sub_569D80`) индексирует их же. Двух порядков там нет и быть
    /// не может.
    ///
    /// Порт держал два: панель считалась в [`Self::hud_state`], а клавиши — здесь, по порядку
    /// расстановки. Пока хакер стоял первым и там и там, разницы не было; как только Джоб вступил
    /// и панель подняла хакера в голову, клавиши разошлись с картинкой — владелец 2026-08-20:
    /// «в HUD да, а кнопки вызова поменялись местами: хакера пришлось звать двойкой, Джоба
    /// единицей».
    ///
    /// Правило порядка — `docs/audit/recon-squad-panel-order.md`: сортировки нет, тело с именем
    /// прототипа `player` поднимается в голову (`[ДИЗ]` `0x56C489` + `0x517292`), остальные идут
    /// порядком обхода. Техника сюда не попадает: `[ДИЗ]` `0x570C9E` спрашивает слот
    /// `AsHuman()` ДО команды, и у машины он отдаёт `NULL`.
    ///
    /// ⚠️ **`R4a1b`: «порядок расстановки» здесь означает теперь порядок НОМЕРОВ.**
    /// [`Self::bodies`] обходит реестр по слотам (`[ДИЗ 0x513AF0]`), а не список расстановки, и
    /// после `disappear` + `spawnz` эти два порядка расходятся — новый боец встаёт в панели на
    /// место, чей номер освободился. У оригинала `PersonIconMgr` кормится тем же обходом, так что
    /// это шаг К нему; расхождение записано в `crates/kdgame/oracle/KNOWN_DIVERGENCES.md`.
    ///
    /// **`R5f`: отбор «свой человек» идёт общей дверью [`Self::player_squad_people`]**, то есть
    /// маской `(0x100, 4, 0x3B0000)`. Это ровно та пара, которую называет док выше: `[ДИЗ
    /// 0x570C9E]` спрашивает `AsHuman()` (вид `0x100`) ДО команды (`4`). До правки здесь стоял
    /// широкий обход со строковым фильтром `team == "player"` плюс отдельное `!is_vehicle` —
    /// второе теперь снимает сама маска вида.
    ///
    /// **`R9`: у этого места ЕСТЬ имя в оригинале — `sub_56D520`, начальная сборка панели
    /// (`PersonIconMgr`)**: она чистит `GameScreen+0x9C` (`[ДИЗ 0x56D59A]`) и заполняет строки
    /// тем же обходом — `[ДИЗ 0x56D5A5: push 0x3b0000; 0x56D5AA: push 4; 0x56D5AF: push 0x100]`,
    /// на каждое тело `sub_56C440`. Соответствие живёт ЗДЕСЬ, у функции, а не записью
    /// соответствий: у `sub_56D520` в порте нет отдельного вызывающего (инвариант 4
    /// `HANDOFF.md`), порядок панели — это и есть данный список.
    ///
    /// ⚠️ **`is_gone` при этом остаётся, и это НЕ то же условие, что снято у
    /// [`Self::player_squad_people`].** Там его сняли потому, что у четырёх узлов оригинала
    /// (`sub_5287F0`, `sub_589E10`, `sub_5C64B0`, `sub_5C6780`) его нет ни одного; здесь узел
    /// другой — `PersonIconMgr`, — и про его отбор по здоровью разведка не говорит ничего.
    /// Условие стоит с `M7.6` и снимается только той задачей, которая разведает, как оригинал
    /// показывает портрет погибшего бойца (состояние `_dead`, `off_6F2104`).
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

    /// Gates three and four of `sub_5C62E0`: is there room in the squad, and does the player outrank
    /// the candidate. Answers the `str_res` key of the refusal, or `None` when the join may proceed.
    ///
    /// # Room — `sub_5C64B0(candidate, 4)`, все константы `[ДИЗ]`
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
    /// «Такие же» — это тела с ТЕМ ЖЕ значением байта `+108`, а `+108` есть отрицание колонки
    /// `cannot_dismiss` ([`PopulationPlacement::cannot_dismiss`]).
    /// `[ДАН]` `cannot_dismiss = yes` стоит ровно у одной строки из 166 — у `player`.
    ///
    /// ⇒ **на шипнутых данных предел равен 6: игрок плюс пять героев.** Игрок сидит в своей
    /// категории один, поэтому «таких же» у кандидата-героя считает только героев, и шестой герой
    /// получает отказ. Порог «всего >= 8» при этом не срабатывает никогда.
    ///
    /// Это ровно то, что владелец помнит по оригиналу («максимум хакер + 5 бойцов»), и то, что
    /// говорит текст отказа `gqs_can_not_add_hero` — «не более шести».
    ///
    /// # Rank — `sub_5C6800(player, candidate)` `[ПСК]`
    ///
    /// ```text
    /// v3 = rank(кандидат);
    /// if (rank(игрок) >= v3) return 1;
    /// … str_res["gqs_cannot_add_hero_no_rank"] … return 0;
    /// ```
    ///
    /// `[ДАН]` в `people.txt` колонка `rank` равна `0` у всех 166 строк, так что на шипнутых данных
    /// эти ворота не отказывают никому. Они здесь потому, что их считает оригинал, а поднимает
    /// звание акт `add_rank`, которого у порта пока нет — строка в `PLAN.md`.
    ///
    /// ⚠️ Прогон без тела игрока (отладочный `-level` без отряда) читать звание не у кого; ворота
    /// тогда пропускают, а не отказывают — см. [`Self::player_body`].
    pub(in crate::level::scene) fn join_refusal(
        &self,
        candidate_rank: i32,
        candidate_cannot_dismiss: bool,
    ) -> Option<&'static str> {
        let mut total = 0usize;
        let mut same_kind = 0usize;
        // `R5.2`: обход реестра маской `(0x100, 4, 0x3B0000)` — `[ДИЗ 0x5C6504]`
        // `push 0x3b0000 / push 4 / push 0x100`, разбор в [`Self::player_squad_people`]. Оба
        // счётчика оставлены как были: `v3` растёт ДО любого отбора (`[ДИЗ 0x5C672D: inc ebx]`),
        // `v2` — только у тел с тем же байтом `+108`.
        for (_, placement) in self.player_squad_people() {
            total += 1;
            if placement.cannot_dismiss == candidate_cannot_dismiss {
                same_kind += 1;
            }
        }
        // `cmovne ecx, edx`: категория НЕнулевая -> 5. Байт `+108` есть `!cannot_dismiss`, поэтому
        // «ненулевая категория» читается как «этого бойца можно выгнать».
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
