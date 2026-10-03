//! Мир: техника, посадка пассажиров, экипаж.

use crate::level::scene::*;

impl GameScene {
    /// **`N2` ≙ `sub_51FAD0`: переложить тело между «на карте» и «внутри носителя».**
    ///
    /// ```text
    /// 0x51fadd  mov  esi, [edx+8]                ; слово ДО правки
    /// 0x51fae0  mov  [ecx+0x118], eax            ; поле «носитель» -- сам указатель
    /// 0x51fae6  test eax, eax / je               ; развилка по нулю
    /// 0x51faea  or  [edx+8], 0x20000 / and ~0x10000
    /// 0x51fb00  or  [edx+8], 0x10000 / and ~0x20000
    /// 0x51fb1a  cmp  esi, [ecx+8]                ; слово ДО против слова ПОСЛЕ
    /// 0x51fb1e  je   0x51fb2d                    ; ...совпали -- рассылки НЕ будет
    /// 0x51fb22  push 7 / call 0x50f660           ; иначе оповещение 7 по шине САМОГО ПАССАЖИРА
    /// ```
    ///
    /// ⛔ **Сторож «слово изменилось» — не оптимизация.** `sub_581EC0` зовёт эту функцию ДВАЖДЫ
    /// подряд с теми же аргументами (`[ДИЗ 0x581F38]` и `[ДИЗ 0x581F7F]`), и второй раз слово уже
    /// стоит как надо — оповещение уходит РОВНО ОДНО. Реализация, шлющая безусловно, дала бы на
    /// каждую посадку два оповещения `7`, то есть две реплики озвучки.
    ///
    /// Здесь второй вызов не воспроизводится (действие идемпотентно), но сторож нужен и без него:
    /// высадка уже стоящего на земле не обязана будить подписчиков.
    pub(in crate::level::scene) fn seat_passenger(
        &mut self,
        passenger: usize,
        carrier: Option<usize>,
    ) {
        let Some(body) = self.entities.payload_mut(passenger) else {
            return;
        };
        body.carrier = carrier;
        let word_changed = self
            .entities
            .set_place_in_carrier(passenger, carrier.is_some());
        if word_changed {
            self.dispatch_entity_event(passenger, EntityEvent::PLACE_CHANGED, EventArg::None);
        }
    }

    /// **`N2.2` ≙ `sub_516E60` + слот 3 + слот 4: посадить `passenger` в `carrier`.**
    ///
    /// ⛔ **Оповещений `7` на посадку ДВА, и второе долго было пропущено.** `sub_516E60` —
    /// посимвольное зеркало `sub_515920` (`[ДИЗ 0x516E75: call [eax+0x10]]` слот 4,
    /// `[ДИЗ 0x516E78: mov ecx, [esi+0x4c]]` носитель, `[ДИЗ 0x516E7D: push 7]` безусловно), так
    /// что посадка и высадка будят подписчиков носителя одинаково. Второе оповещение приходит
    /// изнутри `sub_51FAD0` и идёт по шине ПАССАЖИРА ([`Self::seat_passenger`]).
    ///
    /// Отвечает, состоялась ли посадка. Порядок и развилки — `logic::carrier`, свойства 1–4; здесь
    /// живёт ровно то, что у оригинала лежит вне полей стратегии: сторона носителя, поле
    /// «носитель» у пассажира и счётчик бойцов игрока на узле сцены.
    ///
    /// ⛔ **Дверь «можно ли» отдельная, и зовётся она ЗДЕСЬ, а не внутри посадки.** У оригинала
    /// слот 3 (`sub_5804D0`) спрашивает вызывающий, а слот 4 сажает без единой проверки; два
    /// вызывающих слота 5 (`sub_598770`, `sub_5824F0`) слот 3 не спрашивают вовсе.
    ///
    /// ⚠️ **Сторона правится СЛОВОМ записи, строка [`PopulationPlacement::team`] остаётся
    /// прежней.** У оригинала другого хозяина стороны нет вовсе (`sub_515A30`/`sub_518F80` правят
    /// слово и больше ничего), а строка — второй хозяин порта, и `R5b` его нарочно не сносил.
    /// Наблюдаемое следствие названо: обходы по маске (эта задача, `R9`) увидят у ничейного
    /// носителя новую сторону сразу, а читатели СТРОКИ — нет. ⚠️ [`Self::party_joint_masks`] в их
    /// числе больше НЕ значится: эта же задача перевела её на маску, и единственный оставшийся
    /// заметный читатель строки — `AiWorld::side_bodies`.
    pub(in crate::level::scene) fn board_carrier(
        &mut self,
        carrier: usize,
        passenger: usize,
    ) -> bool {
        let (Some(carrier_word), Some(passenger_word)) = (
            self.entities.entry(carrier).map(|entry| entry.word()),
            self.entities.entry(passenger).map(|entry| entry.word()),
        ) else {
            return false;
        };
        let capacity = self
            .try_body(carrier)
            .map_or(0, |placement| placement.carrier_capacity);
        let threshold = self
            .try_body(carrier)
            .map_or(0, |placement| placement.driver_skill_required);
        let already_seated = self.carrier_of(passenger).is_some();
        if !carrier::can_board(
            already_seated,
            carrier_word.team(),
            passenger_word.team(),
            capacity,
            self.crew_count_of(carrier),
        ) {
            return false;
        }
        // Свойство 2: ничейный носитель принимает сторону севшего, ПАРОЙ вызовов, как у оригинала.
        let unowned = carrier_word.team() == registry::TEAM_CREATED;
        if unowned {
            self.entities
                .clear_word_bits(carrier, u32::from(registry::TEAM_CREATED));
            self.entities
                .set_word_bits(carrier, u32::from(passenger_word.team()));
        }
        // Свойства 3 и 4 — внутри стратегии; она же и заводится здесь, первой посадкой.
        let skill = Self::driver_skill_of(self.try_body(passenger));
        let crew = self.entities.payload_mut(carrier).map(|body| {
            body.crew
                .get_or_insert_with(carrier::CrewStrategy::new)
                .board(passenger, unowned, threshold, skill)
        });
        if crew.is_none() {
            return false;
        }
        // `[ДИЗ 0x581F38]` (и повторно `0x581F7F`) — поле «носитель» плюс пара битов места.
        self.seat_passenger(passenger, Some(carrier));
        // Фигура посаженного скрывается с карты (sub_548450(0), см. park_figure).
        self.park_figure(passenger);
        // `[ДИЗ 0x581F4F..0x581F70]` — счётчик бойцов игрока на узле носителя.
        if passenger_word.team() == registry::TEAM_PLAYER_SQUAD {
            if let Some(body) = self.entities.payload_mut(carrier) {
                body.player_aboard += 1;
            }
        }
        // **Хвост `sub_516E60`, точное зеркало `sub_515920`** — и он был пропущен:
        //
        // ```text
        // 0x516e6b  je   0x516e78        ; стратегии нет -- слот 4 ПРОПУСКАЕТСЯ...
        // 0x516e75  call [eax+0x10]      ; ...иначе слот 4
        // 0x516e78  mov  ecx, [esi+0x4c] ; ...а дальше -- НОСИТЕЛЬ
        // 0x516e7d  push 7 / call 0x50f660 ; и оповещение 7 по ЕГО шине, БЕЗУСЛОВНО
        // ```
        //
        // ⇒ на посадку уходит ДВА оповещения `7`: одно по шине пассажира (изнутри `sub_51FAD0`,
        // и только если слово изменилось) и одно по шине носителя (отсюда, всегда).
        self.dispatch_entity_event(carrier, EntityEvent::PLACE_CHANGED, EventArg::None);
        true
    }

    /// **`N2`: вторая половина переиспользования номера — уходящий ПАССАЖИР.**
    ///
    /// [`Self::forget_body_number`] закрывает случай «ушёл НОСИТЕЛЬ»: его пассажиры возвращаются на
    /// карту. Обратного у порта не было, и это дефект той же природы: у носителя оставались
    /// `driver == Some(мёртвый номер)`, завышенный счётчик экипажа ([`Body::crew_count`]) и
    /// завышенный [`Body::player_aboard`]. У оригинала такого не бывает вовсе — поле «носитель»
    /// там указатель, а слот 5 отрабатывает на всяком выбывании через `sub_515920`.
    ///
    /// Зовётся ПЕРЕД снятием записи, иначе читать сторону уходящего было бы уже не у кого.
    pub(in crate::level::scene) fn leave_any_carrier(&mut self, number: usize) {
        let Some(carrier) = self.carrier_of(number) else {
            return;
        };
        self.unboard_passenger(carrier, number);
    }

    /// **`N2.3` ≙ `sub_515920`: высадить одного пассажира из `carrier`.**
    ///
    /// ```text
    /// 0x515926  mov  ecx, [esi+0x48] ; стратегия экипажа
    /// 0x51592b  je   0x515938        ; её нет -- слот 5 ПРОПУСКАЕТСЯ...
    /// 0x515935  call [eax+0x14]      ; ...иначе слот 5
    /// 0x515938  mov  ecx, [esi+0x4c] ; ...а дальше -- НОСИТЕЛЬ
    /// 0x51593d  push 7 / call 0x50f660 ; и оповещение 7 по ЕГО шине, БЕЗУСЛОВНО
    /// ```
    ///
    /// ⚠️ Прежняя запись разведки («при отсутствии стратегии молча выходит») читала `je` как выход
    /// из функции. Он перепрыгивает только вызов слота: рассылка стоит за меткой перехода.
    pub(in crate::level::scene) fn unboard_passenger(&mut self, carrier: usize, passenger: usize) {
        if self
            .entities
            .payload(carrier)
            .is_some_and(|body| body.crew.is_some())
        {
            self.unboard_slot5(carrier, passenger);
        }
        self.dispatch_entity_event(carrier, EntityEvent::PLACE_CHANGED, EventArg::None);
    }

    /// **`N2.3` ≙ слот 5 `sub_5814D0`** — вычесть из экипажа, вернуть носителю «ничьё», если он
    /// опустел, освободить руль и, если надо, найти нового водителя ОБХОДОМ реестра.
    ///
    /// ```text
    /// 0x581545  push 0x3b0000 / push 0xff / push 0x100 ; обход по ВСЕМ людям любой стороны
    /// 0x58159f  cmp  eax, ebx            ; его носитель -- этот самый
    /// 0x5815c8  cmp  eax, esi / jle      ; порог <= навыка -> за руль
    /// 0x5815d9  mov  [eax+4], edi        ; ...и обход обрывается
    /// ```
    pub(in crate::level::scene) fn unboard_slot5(&mut self, carrier: usize, passenger: usize) {
        // `R8`: состояние отцепления — общая функция с высадкой захода
        // ([`unboard_state`], там пошаговый `[ДИЗ]`); здесь остаётся только РАССЫЛКА по шине
        // пассажира, которой у захода нет (сцены ещё нет).
        let word_changed = unboard_state(&mut self.entities, carrier, passenger);
        if word_changed {
            self.dispatch_entity_event(passenger, EntityEvent::PLACE_CHANGED, EventArg::None);
        }
    }

    /// **`N2.3` ≙ `sub_598770`: высадить ВСЕХ пассажиров носителя на свободные клетки.**
    ///
    /// ```text
    /// 0x598800  call 0x55c0d0            ; свободные клетки вокруг габарита
    /// 0x59880b  push 0x20000 / push 0xff / push 0x100  ; ⚠️ третья маска РОВНО 0x20000
    /// 0x598830  call 0x515ef0 / je       ; пока в носителе кто-то есть
    /// 0x598876  call 0x515ee0            ; чей носитель...
    /// 0x598898  cmp  eax, [edi+0x14]     ; ...по НОМЕРУ равен этой машине
    /// 0x5988ab  call 0x515920            ; отцепить
    /// 0x5988c4  call 0x510c20            ; равномерный выбор клетки из оставшихся
    /// 0x5988f0  call 0x547930 / 0x55cd10 ; поставить туда и занять клетку
    /// 0x598920  ...                      ; и ВЫЧЕРКНУТЬ клетку из списка
    /// 0x598953  call 0x515ef0 / jne      ; условие цикла -- экипаж не пуст
    /// ```
    ///
    /// ⛔ **Третья маска именно `0x20000`.** Возьми здесь `0x3B0000`, и в высадку попали бы пешие:
    /// у них поле «носитель» пусто, отбор по нему их отсеет, но обход стал бы линейным по всей
    /// карте, а главное — эта же маска отличает второй проход выхода с уровня от третьего.
    ///
    /// ⚠️ **Пустой список клеток у оригинала — `CasusImprovisus`** (строка `0x6954D0`,
    /// `[ДИЗ 0x59899C]`), то есть отказ уровня. Порт вместо этого прекращает высадку и отвечает
    /// `false` — смягчение, записанное в `oracle/KNOWN_DIVERGENCES.md` ещё описанием шва
    /// [`crate::logic::ai_bus::BusWorld::drop_passengers`].
    pub(in crate::level::scene) fn drop_all_passengers(&mut self, carrier: usize) -> bool {
        let Some(grid) = self.grid.as_ref() else {
            return false;
        };
        let Some(placement) = self.try_body(carrier) else {
            return false;
        };
        let (hex, rings) = (placement.hex, placement.footprint_rings);
        // ⛔ **`occupied`, а НЕ `free`.** `[ДИЗ 0x55C5E9: cmp dword ptr [eax + 0x30], 0; jne]` —
        // клетка годится, когда поле занятости РАВНО нулю. Здесь стояло `Option::is_none`, то есть
        // массив «пуста ли клетка», и отбор работал наизнанку: свободные отбрасывались, а занятые
        // — включая габарит самого носителя — оставались. Держит правку
        // `a_dropped_passenger_never_lands_on_an_occupied_cell`.
        let occupied: Vec<bool> = self
            .occupancy_by_hex()
            .iter()
            .map(Option::is_some)
            .collect();
        let mut cells = carrier::drop_cells(grid, &occupied, hex, rings);
        let mut dropped = false;
        // ⚠️ Верхняя граница — своя, порт-сторонняя: у оригинала цикл кончается по исчерпанию
        // обхода, а здесь обход строится заново каждый раз (реестр меняется под ним), и без
        // границы ошибка в отборе дала бы вечный цикл вместо красного теста.
        for _ in 0..registry::SLOTS {
            if self.crew_count_of(carrier) == 0 || cells.is_empty() {
                break;
            }
            let Some(passenger) = self
                .entities
                .walk(
                    registry::KIND_PEOPLE,
                    registry::ANY_TEAM,
                    registry::PLACE_IN_CARRIER,
                )
                .find(|(_, entry)| entry.payload().carrier() == Some(carrier))
                .map(|(number, _)| number)
            else {
                break;
            };
            self.unboard_passenger(carrier, passenger);
            // гибель/уход носителя выбрасывает экипаж ВИДИМЫМ (`sub_5824F0`,
            // [ДИЗ 0x582666]) — фигура каждого возвращается на карту.
            self.unpark_figure(passenger);
            let pick = self.rng.next_below(u32::try_from(cells.len()).unwrap_or(1)) as usize;
            let cell = cells.remove(pick.min(cells.len() - 1));
            self.place_body_on_hex(passenger, cell);
            dropped = true;
        }
        dropped
    }

    /// `sub_547930`: переставить тело на клетку `hex`.
    ///
    /// Место и гекс правятся вместе — [`PopulationPlacement::position`] у порта это копия центра
    /// гекса ([`PopulationPlacement::position`]'s own doc), и разъехавшись они дают фигуру, стоящую
    /// не на своей клетке.
    ///
    /// ⚠️ **Отдельного «занять клетку» (`sub_55CD10`) здесь нет и быть не может**: занятость у порта
    /// не хранится, а ВЫВОДИТСЯ из размещений ([`Self::occupancy_by_hex`]), так что перестановка
    /// тела и есть занятие клетки. Прежняя подпись обещала второе действие, которого в теле нет.
    ///
    /// ⛔ **Из этого НЕ следует, что двое не встанут на одну клетку.** Список мест высадки
    /// снимается ОДИН раз, до цикла (`[ДИЗ 0x598800]`), и повторы в нём законны
    /// ([`carrier::drop_cells`]) — так что жребий способен вынуть одну и ту же клетку дважды. У
    /// оригинала ровно то же: `sub_55CD10` метит клетку занятой, но уже снятый список от этого не
    /// перебирается. Пересчитывать занятость на каждом шаге значило бы чинить оригинал.
    pub(in crate::level::scene) fn place_body_on_hex(&mut self, body: usize, hex: usize) {
        let centre = self
            .grid
            .as_ref()
            .and_then(|grid| grid.hexes.get(hex))
            .map(|cell| cell.center);
        if let Some(placement) = self.try_body_mut(body) {
            placement.hex = hex;
            if let Some(centre) = centre {
                placement.position = centre;
            }
        }
        self.grid_overlay_dirty = true;
    }

    /// **Навык вождения пассажира = колонка `mechanics` этой строки `people.txt`.**
    ///
    /// Читатель оригинала — `sub_5165A0` = `mov eax,[ecx+38h]` от объекта `[[пассажир+0x18]+0x4C]`;
    /// инициализирует его `sub_511DF0` конструктор статора: `[ДИЗ 0x511EDA] a1[14] = v4[22]`, где
    /// dword 22 `HumanInfo` = байт `+0x58`, а тот — колонка `mechanics` (смещение сверено с
    /// загрузчиком `sub_5193A0`: mechanics → a1+88). Единственный писатель-модификатор —
    /// `sub_514430` (перенос базовых статов `sub_5C3770` и бонус костюма `sub_589840`). Разведка:
    ///
    /// ⇒ навык — это [`PopulationPlacement::mechanics`], уже снятый при загрузке. `None` значит
    /// «не человек» (машина, торговец) — «навыка нет», как и у любой другой колонки этого ряда.
    pub(in crate::level::scene) fn driver_skill_of(
        placement: Option<&PopulationPlacement>,
    ) -> Option<i32> {
        placement.and_then(|placement| placement.mechanics)
    }

    /// В ком сидит это тело — см. док [`Body::carrier`], там же адрес.
    pub(in crate::level::scene) fn carrier_of(&self, number: usize) -> Option<usize> {
        self.entities.payload(number).and_then(Body::carrier)
    }

    /// Сколько сейчас в экипаже — см. док [`Body::crew_count`].
    pub(in crate::level::scene) fn crew_count_of(&self, number: usize) -> u32 {
        self.entities.payload(number).map_or(0, Body::crew_count)
    }

    /// Кто за рулём — см. док [`Body::driver`] и
    /// [`crate::logic::carrier::CrewStrategy::driver`], там же адрес слота.
    pub(in crate::level::scene) fn driver_of(&self, number: usize) -> Option<usize> {
        self.entities.payload(number).and_then(Body::driver)
    }
}

/// (живой прогон 09.09 вечер-4: «трамвай уехал и просто высадил хакера на том месте,
/// где он садился»): экипаж ИСЧЕЗНУВШЕГО носителя, ждущий нового корпуса.
///
/// Трамвай china_town «ездит» телепортом акта `_bus_turn.act`: `disappear(city_bus_02) &
/// spawnz(city_bus_02a)` одним триггером. Оригинал бросает экипаж «в никуда» (разведка
/// `docs/audit/2026-09-09-kdr144-crew-of-vanishing-carrier.md` §1), владелец ждёт ЕЗДУ — порт
/// переносит пассажиров в ТОТ НОВЫЙ корпус, что появляется в этом же прогоне скриптовой очереди
/// (FIFO: порядок `disappear`-ов совпадает с порядком `spawnz`-ов в акте). Фигуры при переносе
/// остаются запаркованными — боец «едет» невидимым, как едущий в машине. Если нового корпуса в
/// этом прогоне не случилось (трамвай исчез окончательно, `china_train_01_move_3`), остаток
/// выбрасывается видимо на клетки вокруг СТАРОГО места носителя — путь гибели `sub_5824F0`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::level::scene) struct RespawnCrew {
    /// Где стоял исчезнувший носитель — точка выброса, если новый не придёт.
    pub(in crate::level::scene) hex: usize,
    /// Его габаритные кольца — для [`crate::logic::carrier::drop_cells`].
    pub(in crate::level::scene) rings: usize,
    /// Пассажиры, снятые с носителя «в пути» (фигуры запаркованы).
    pub(in crate::level::scene) passengers: Vec<usize>,
    /// Живой прогон (другой запуск, вечером): «трамвай уехал, хакер остался где сел».
    /// Фолбэк-выброс не должен срабатывать в конце ТОГО ЖЕ кадра: листья одного акта могут
    /// разойтись по кадрам (очередь «start ИЛИ update, никогда оба»), и мгновенная чистка
    /// высаживала экипаж ДО того, как наследник успел встать. Выброс — только после дедлайна
    /// (2 с игрового времени с многократным запасом поверх любых межкадровых разрывов).
    pub(in crate::level::scene) due_tick: u64,
}
