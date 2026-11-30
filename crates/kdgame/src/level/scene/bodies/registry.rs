//! Реестр тел: доступ к телам, номера, снимок реестра.

use crate::level::scene::*;
use crate::logic::placement::PopulationPlacement;

impl GameScene {
    /// ⛔ Единственный переводчик «тело» → «нарисованное тело» ([`Self::drawn_body`]). `None` — тело не рисуется вовсе (торговец, несобравшийся скин): пуш в рендер не делается (раньше уходил в ЧУЖОЙ слот или за границу списка).
    /// ⚠️ Любой новый вызов `GpuLevel::set_character_*_override` / `character_bone_world` обязан идти сюда: без перевода код МОЛЧА работает на картах без пропущенных тел (`h_house`: 31 = 31) и ломается там, где пропуски есть (`china_town`: 71 против 68) — фигурка стояла на месте, пока очки списывались и кольцо выделения уезжало на новый гекс.
    #[must_use]
    pub fn drawn_body(&self, placement: usize) -> Option<usize> {
        self.world
            .entities
            .payload(placement)
            .and_then(|body| body.drawn)
    }

    /// ЕДИНСТВЕННАЯ дверь к телу — по номеру сущности. `{ДИЗ 0x515C40}` «взять сущность по номеру» у оригинала — одно чтение слота (`mov eax,[edx+ecx*4]`) с проверкой `id == 0 || id >= 0x100`, бросающей исключение. Здесь то же: номер вне массива или пустой слот — паника, а не тихий возврат чужого тела.
    ///
    /// # Паника
    ///
    /// Номера `number` на этой карте нет.
    #[must_use]
    pub fn body(&self, number: usize) -> &PopulationPlacement {
        self.try_body(number)
            .unwrap_or_else(|| panic!("{}", Self::no_such_body(number)))
    }

    /// [`Self::body`] на запись.
    ///
    /// # Паника
    ///
    /// Номера `number` на этой карте нет.
    pub fn body_mut(&mut self, number: usize) -> &mut PopulationPlacement {
        self.try_body_mut(number)
            .unwrap_or_else(|| panic!("{}", Self::no_such_body(number)))
    }

    /// Тело по номеру, либо `None` — для номера вне массива и освободившегося слота.
    #[must_use]
    pub fn try_body(&self, number: usize) -> Option<&PopulationPlacement> {
        Self::body_of(&self.world.entities, number)
    }

    /// [`Self::try_body`] на запись.
    pub fn try_body_mut(&mut self, number: usize) -> Option<&mut PopulationPlacement> {
        Self::body_of_mut(&mut self.world.entities, number)
    }

    /// Та же дверь для места, которое заимствует сцену ПО ЧАСТЯМ. [`Self::body_mut`] держит всю сцену, а половине правок тела нужны ещё таблицы предметов, генератор, склад выпавшего: такое место разбирает `self` на поля (`let Self { .. } = self`) и приходит сюда с реестром — перевод «номер → тело» остаётся ОДНИМ выражением, а не расходится по десятку `payload_mut(n)`.
    pub(in crate::level::scene) fn body_of_mut(
        entities: &mut registry::Registry<Body>,
        number: usize,
    ) -> Option<&mut PopulationPlacement> {
        entities.payload_mut(number).map(|body| &mut body.placement)
    }

    /// [`Self::body_of_mut`] на чтение.
    pub(in crate::level::scene) fn body_of(
        entities: &registry::Registry<Body>,
        number: usize,
    ) -> Option<&PopulationPlacement> {
        entities.payload(number).map(Body::placement)
    }

    /// Наборы клипов обеих стоек этого тела ([`Body::stance_pools`]).
    pub(in crate::level::scene) fn body_pools(&self, number: usize) -> Option<&BodyPools> {
        self.world
            .entities
            .payload(number)
            .and_then(|body| body.stance_pools.as_ref())
    }

    /// Что торговец продаёт ([`Body::stock`]); `None` у всех, кто не прилавок, и у номера без тела.
    pub(in crate::level::scene) fn body_stock(&self, number: usize) -> Option<&[carried::Carried]> {
        self.world
            .entities
            .payload(number)
            .and_then(|body| body.stock.as_deref())
    }

    /// Номер тела с НАИМЕНЬШИМ номером, у которого есть прилавок, — обходом реестра. Один вызывающий, отладочный ([`Self::debug_open_screen`]): у игры торговец приходит от клика по телу.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub(in crate::level::scene) fn first_trader_with_stock(&self) -> Option<usize> {
        self.world
            .entities
            .walk(registry::ANY_KIND, registry::ANY_TEAM, registry::ANY_PLACE)
            .find(|(_, entry)| entry.payload().stock.is_some())
            .map(|(number, _)| number)
    }

    /// [`Self::body_stock`] на запись.
    pub(in crate::level::scene) fn body_stock_mut(
        &mut self,
        number: usize,
    ) -> Option<&mut Vec<carried::Carried>> {
        self.world
            .entities
            .payload_mut(number)
            .and_then(|body| body.stock.as_mut())
    }

    /// Текст отказа — один на обе двери: номер и границы называются одинаково.
    pub(in crate::level::scene) fn no_such_body(number: usize) -> String {
        format!(
            "тела с номером {number} на карте нет (номера сущностей 1..{})",
            registry::SLOTS
        )
    }

    /// «Пройти всех» — ОБХОД РЕЕСТРА, `walk(0x700, 0xFF, 0x3B0000)`. `{ДИЗ 0x50DD1A push 0x3b0000; 0x50DD1F push 0xff}` — три самые широкие маски («не сужать»); пределы `0x700`/`0x3B0000` всё равно зашиты в шаг итератора ([`crate::logic::registry::selects`]). Выдаёт `(номер сущности, тело)` по возрастанию номера.
    /// ⛔ Не перебор списка: у реестра дырки от освободившихся номеров, число слотов ничего не значит; «сколько тел» считает этот обход.
    /// Тело берётся ПРЯМО ИЗ ЗАПИСИ, не вторым обращением по номеру: у оригинала шаг `sub_513AF0` уже держит указатель на сущность (`{ДИЗ 0x513B02 test ebx,ebx}`), разыменование итератора его отдаёт. Прежний `expect("реестр выдал номер, за которым нет тела")` был единственным местом сверки двух хозяев — сверять стало нечего.
    pub fn bodies(&self) -> impl Iterator<Item = (usize, &PopulationPlacement)> + '_ {
        self.world
            .entities
            .walk(registry::ANY_KIND, registry::ANY_TEAM, registry::ANY_PLACE)
            .map(|(number, entry)| (number, entry.payload().placement()))
    }

    /// Обход ПРИЦЕЛА и ПУЛИ — узкая маска `(0x700, 0xFF, 0x10000)` ≙ `sub_5208F0`. Не «единственный
    /// во всём корпусе»: `sub_566740` (выход с уровня) тоже сужает третью маску, но и первые две:
    /// ```text
    /// 0x566814  push 0x10000      ; sub_566740 -- выход с уровня
    /// 0x566819  push 4
    /// 0x56681e  push 0x100
    /// 0x56682e  call 0x5205f0     ; begin(0x100, 4, 0x10000)
    /// ```
    /// ```text
    /// 0x520cd2  push 0x10000        ; третья маска -- ТОЛЬКО «сама на карте»
    /// 0x520cd7  push 0xff           ; сторону не сужать
    /// 0x520ce2  push 0x700          ; вид не сужать
    /// 0x520ce8  call 0x516550       ; сам реестр
    /// 0x520cef  call 0x5205f0       ; begin(...)
    /// ```
    /// ⇒ севшее в носителя тело не выдаётся: посадка переключает бит места `0x10000` ⇄ `0x20000`
    /// ([`registry::EntityWord::with_place_in_carrier`]), маска `0x10000` его не пересекает
    /// ([`registry::selects`], `{ДИЗ 0x513B1C: and eax,ebx; 0x513B1E: test eax,0x3B0000}`) — прицел
    /// не наводится на пассажира, пуля не летит.
    /// Четыре отбора в цикле `sub_5208F0`: ① `{ДИЗ 0x520D32, 0x59C750, 0x520D3A}` — исключённый
    /// номер (у вызывающего, `filter` по номеру стрелка); ② `[ДИЗ 0x520D49, 0x520D50, 0x5172E0,
    /// 0x520D57]` — бит 17: НЕ переносится, ветка мертва (переход `0x520D57` не берётся); ③ `{ДИЗ
    /// 0x520D5D}` — при бите `0x02` тело с непоказанной ФИГУРОЙ: подключить нечем
    /// (`shot::TracerMask::only_visible_bodies`); ④ `{ДИЗ 0x520D79}` — при бите `0x20` тело, из
    /// глаз которого смотрит камера: у вызывающего `Self::update_cursor_pick`.
    /// ⛔ Сторож ② недостижим: единственный писатель битов места `sub_51FAD0` в обеих ветках ставит
    /// один и снимает другой (`{ДИЗ 0x51FAEA}` + `{ДИЗ 0x51FAF7}`; `{ДИЗ 0x51FB00}` + `[ДИЗ
    /// 0x51FB0D]`), конструктор рождает запись с битом 16 (`{ДИЗ 0x51173C}`), других писателей
    /// среди 10041 функций нет. Инвариант держит `logic::registry`
    /// `the_two_place_bits_are_mutually_exclusive_so_the_two_walks_never_overlap` (краснеет при
    /// независимых битах).
    /// Узкий обход (`sub_5208F0`) зовут `Self::update_cursor_pick` (`sub_55D980` →
    /// `sub_4993C0(103)`) и `Self::fire_one_bullet` (`sub_5BDE90` → `sub_4993C0(128)`, `[ДИЗ
    /// 0x5BDEC6]`); остальные 34 вызывающих [`Self::bodies`] — на широкой маске. ⚠️ У пули сужение
    /// поведения не меняет: луч идёт на уровне глаз, цилиндр наведения вдвое ниже — на ровной земле
    /// трассировка не находит никого.
    pub fn bodies_on_map(&self) -> impl Iterator<Item = (usize, &PopulationPlacement)> + '_ {
        self.world
            .entities
            .walk(
                registry::ANY_KIND,
                registry::ANY_TEAM,
                registry::PLACE_ON_MAP,
            )
            .map(|(number, entry)| (number, entry.payload().placement()))
    }

    /// Номера всех тел карты тем же обходом, что [`Self::bodies`] — для места, которому нужен один номер, а тело оно возьмёт потом (в том числе через `&mut self`).
    pub fn body_numbers(&self) -> impl Iterator<Item = usize> + '_ {
        self.world
            .entities
            .walk(registry::ANY_KIND, registry::ANY_TEAM, registry::ANY_PLACE)
            .map(|(number, _)| number)
    }

    /// ⛔ Всё, что сцена держит С КЛЮЧОМ-НОМЕРОМ и что не переживает освобождение слота: `[ДИЗ
    /// 0x51F5C2..0x51F5CD]` удаление обнуляет слот и зовёт деструктор, `{ДИЗ 0x516EB7..0x516ECC}`
    /// добавление отдаёт ПЕРВЫЙ СВОБОДНЫЙ слот — номер достаётся следующему телу. Всё ниже
    /// порт-стороннее (у оригинала наследовать нечего).
    /// ⚡ Достижимо КАЖДЫЙ ХОД (`china_town` `_bus_turn.act`: `disappear` двух автобусов и `spawnz`
    /// двух новых). Список ПОЛНЫЙ: заводя хранилище с ключом-номером, дописывай сюда — иначе новое
    /// тело получит чужую точку патруля, врага, бойца отряда или прилавок.
    /// Чистятся: [`CharacterOutbox::facing`], [`DebugFlags::refused_selection_diagnostics`],
    /// [`TurnState::sweep_origin`], [`turn_ring::TurnRing::forget_body`],
    /// [`crate::logic::squad::SquadMember::body`], [`TradeUi::with`], [`CombatInFlight::shot`],
    /// [`CharacterOutbox::shot`], [`TurnState::active_rotation`], `Self::active_movement`,
    /// [`PendingApproaches::use_`], [`MovementState::script_tickets`], [`CursorState::pick_dirty`],
    /// [`Camera::attached_body`]; [`World::selected`] — у вызывающего (`GameScene::disappear`).
    /// Стрелок ([`CombatInFlight::shot`]) у оригинала УКАЗАТЕЛЬ: `{ДИЗ 0x5BA702..0x5BA712}` очередь
    /// пуль (`sub_5BA6B0`) спрашивает `call 0x523a40` и при отказе обнуляет исполнителя; `[ДИЗ
    /// 0x523A90]` `sub_523A40` ищет именно указатель — на переиспользованном номере остаток очереди
    /// не уезжает (у порта, где [`ActiveShot`] держит номер, уехал бы). Номером держится только
    /// цель записи вида 3 (`[ДИЗ 0x5BA715: cmp [edi+0x50], 3]`, `{ДИЗ 0x5BA71B}` → `sub_515C40`) —
    /// перенесённый дефект.
    /// Скриптовая походка: `{ДИЗ 0x633A11..0x633A19}` `PoL::MovePersonAct::start` подписывает
    /// `EntityObserver` на ходока кодом **6** (`call 0x514900`), `{ДИЗ 0x518BD0..0x518BD8}`
    /// выбывание рассылает его, слот 1 `{ДИЗ 0x6336A0..0x6336DE}` обнуляет `act+68`/`act+72`, `[ПСК
    /// 0x633AB0]` `update` идёт при `*(this+68) != 0`. Рассылкой не перенести (`disappear` зовётся
    /// из очереди кампании [`crate::logic::pol::runtime`], повторный `runtime::with` роняет игру):
    /// гашение — в [`MovementState::script_tickets`], [`Self::script_restore_gait`] права вернуть
    /// походку лишена.
    /// [`PendingApproaches::use_`]/[`TurnState::active_rotation`] — порт-сторонние;
    /// [`CursorState::pick_dirty`] — кэш (оригинал ходит по реестру без кэша, `{ДИЗ 0x5208F0}`):
    /// без сброса подсказка висела бы над исчезнувшим телом. Камера вида из глаз держит НОМЕР
    /// ([`Camera::attached_body`], проверка [`Self::drive_person_camera`] каждый кадр): новый жилец
    /// слота оставил бы её в ЧУЖОМ теле, а [`Self::update_cursor_pick`] (предикат ④) перестал бы
    /// его ловить ⇒ гасится как кнопка «глаза» ([`Camera::detach_from_person`]).
    pub(in crate::level::scene) fn forget_body_number(&mut self, number: usize) {
        if let Some((_, gathered)) = &mut self.world.exit_gathering {
            gathered.remove(&number);
        }
        self.outbox.forget(number);
        self.debug.forget(number);
        self.turn.forget(number);
        self.movement.forget(number);
        // Боец отряда связан с телом номером, а не порядком ([`crate::logic::squad::SquadMember::body`]); номер без тела снимается здесь же — иначе `Squad::adopt_poses` нашёл бы по нему НОВОГО жильца слота и увёз бы на следующую карту его позу. Сам боец в списке остаётся: отряд `disappear` не распускает, ему просто нечего показывать на этой карте.
        for member in &mut self.world.squad.members {
            if member.body == Some(number) {
                member.body = None;
            }
        }
        self.trade.forget(number);
        // Объекты слежения за ЭТИМ телом остаются: смерть цели держит их 3 с ([`Self::note_body_death_for_camera`], в том числе у активности самого погибшего); умерла активность тела, следившая за другим, — умирает и её объект.
        self.rig
            .takes
            .retain(|take| take.owner() != number || take.target() == number);
        self.rig.damage_takes.retain(|take| take.owner() != number);
        self.inflight.forget(number);
        self.approaches.forget(number);
        // Кэш наведения; иначе подсказка над свежим трупом висела бы до первого движения мыши.
        self.cursor.pick_dirty = true;
        // Камера вида из глаз — раздел про `Camera::attached_body` в доке двери.
        if self.rig.camera.attached_body() == Some(number) {
            let destination = self
                .rig
                .person_return
                .take()
                .unwrap_or_else(|| self.rig.camera.pose());
            self.rig.camera.detach_from_person(destination);
        }
        // `N2`: и ПАССАЖИРЫ. Поле «носитель» у оригинала — указатель (`sub_515EE0`), у порта номер, и здесь способы расходятся: слот носителя освободится, первый созданный получит тот же номер, и пассажир по номеру «сидел» бы уже в нём. Высадка возвращает им бит `0x10000` — обходам «на карте».
        let orphans: Vec<usize> = self
            .world
            .entities
            .walk(
                registry::ANY_KIND,
                registry::ANY_TEAM,
                registry::PLACE_IN_CARRIER,
            )
            .filter(|(_, entry)| entry.payload().carrier() == Some(number))
            .map(|(passenger, _)| passenger)
            .collect();
        for passenger in orphans {
            self.seat_passenger(passenger, None);
        }
    }

    /// Общий список сущностей — `World::entities`, только на чтение. Реестр живёт в держателе ВЕСЬ ЗАПУСК (`super::entities`, ≙ ленивый статик `0x516550`), сцена держит его в аренду; через смену карты отряд переживает теми же записями и номерами.
    /// Номер слота — номер сущности и номер тела ([`Self::body`]). Отдаётся наружу, иначе проводку реестра нечем проверить: у него пока нет видимого на экране следствия.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn entities(&self) -> &registry::Registry<Body> {
        &self.world.entities
    }

    /// Исчерпан ли пул ОЗ тела? `false` у тела, здоровья которого порт не ведёт (машина, торговец): это ДРУГОЕ утверждение, чем «0 ОЗ» ([`PopulationPlacement::health`]), и счёт их мёртвыми вывел бы всю технику из игры.
    /// ⚠️ Каждый гейт «в игре ли ещё» спрашивает [`Self::is_gone`]. Сейчас они отвечают одно и то же (исчезнувшего тела больше не бывает) и остаются врозь, потому что спрашивают разное: здесь — смерть, там — «может ли тело ещё действовать».
    #[must_use]
    pub(in crate::level::scene) fn is_dead(&self, index: usize) -> bool {
        self.try_body(index)
            .and_then(|placement| placement.health)
            .is_some_and(|health| health.is_dead())
    }

    /// Тела по номеру НЕТ либо оно мертво. Единственный предикат всех проверок «в игре ли ещё»: выделение, стрельба (стрелок и цель), пополнение очков хода, ростер ИИ, занятость гекса, счёт тел на начале хода; раньше каждая решала сама, и большинство ошибалось.
    /// «тела нет» отвечает ДА — прежнее поведение: исчезнувшее тело лежало помеченным и предикат отвечал «да» через пометку, теперь тела в слоте нет, а ответ обязан остаться; иначе гейт `if is_gone(n) { return; }` прошёл бы дальше и упал на [`Self::body`], паникующем по несуществующему номеру.
    /// ⚠️ Не путать с `Self::is_dead`: тот про смерть и по несуществующему номеру отвечает `false` нарочно — исчезновение убийством не является (`recon-script-09` §5).
    #[must_use]
    pub fn is_gone(&self, index: usize) -> bool {
        self.try_body(index).is_none() || self.is_dead(index)
    }

    /// Тело `player` — `sub_5C6B40()`: `sub_5C6A50("player")` (поиск по `sys_id`, любая сторона), затем слот 20 сущности (у бойца — он сам). Адресат скриптового `give` без цели и тело, чей ранг читает гейт покупки (`sub_5882C0`).
    /// {ДИЗ 0x633213..0x633246} Собеседник (`sub_6349C0`) выбора не меняет: обе ветки `GiveItemsAct` с ним сходятся на `0x633246` (найден — `jne`, не найден — второй поиск даёт 0), так что вещь без цели всегда уходит `player`, кто бы ни говорил. Нет такого тела — `sub_6331D0` ничего не выдаёт.
    /// ⚠️ Раньше брался первый боец отряда по номеру: вступившая Лайка с меньшим номером забирала все предметы.
    pub(in crate::level::scene) fn player_body(&self) -> Option<usize> {
        self.body_by_sys_name("player")
    }

    /// Тело с этим `sys_name` или `None` ≙ `sub_5C6A50(name)`, поиск в реестре, с которого начинается каждый сущностный глагол скрипта. Выбывшие тела пропускаются: реестр оригинала их не держит.
    /// ⚠️ Первое — по возрастанию НОМЕРА, потому что [`Self::bodies`] обходит реестр (`{ДИЗ 0x513AF0}` — шаг это `+1` слот с пропуском пустых). На чистой загрузке это то же, что порядок расстановки, после `disappear` + `spawnz` — нет: освободившийся номер достаётся новому телу, и оно отвечает раньше соседей. Это шаг К оригиналу; расхождение записано в
    pub(in crate::level::scene) fn body_by_sys_name(&self, sys_name: &str) -> Option<usize> {
        self.bodies()
            .find(|&(index, placement)| placement.sys_name == sys_name && !self.is_gone(index))
            .map(|(index, _)| index)
    }

    /// Имя тела для строк ленты: ОТОБРАЖАЕМОЕ ({ПСК sub_52B5B0}), код расстановки (`sys_name`) только когда отображаемого нет вовсе.
    pub(in crate::level::scene) fn shown_body_name(&self, index: usize) -> String {
        self.try_body(index)
            .map(|placement| {
                if placement.display_name.trim().is_empty() {
                    placement.sys_name.clone()
                } else {
                    placement.display_name.clone()
                }
            })
            .unwrap_or_default()
    }

    /// Где тело стоит ПРЯМО СЕЙЧАС — оговорка [`ScriptWorld::entity_position`](crate::logic::pol::world::ScriptWorld::entity_position): идущее тело живёт на [`ActiveMovement::body`], а [`PopulationPlacement::position`] дописывается только по концу ходьбы.
    pub(in crate::level::scene) fn entity_world_position(&self, index: usize) -> Option<[f32; 3]> {
        if let Some(active) = self.movement.active.iter().find(|a| a.index == index) {
            return Some(active.body.position().to_array());
        }
        self.try_body(index).map(|placement| placement.position)
    }
}
