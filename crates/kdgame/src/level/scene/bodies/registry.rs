//! Реестр тел: доступ к телам, номера, снимок реестра.

use crate::level::scene::*;

impl GameScene {
    /// ⛔ **Единственный переводчик «тело» → «нарисованное тело»** (поле [`Self::drawn_body`]).
    ///
    /// `None` — тело не рисуется вовсе (торговец, несобравшийся скин), и тогда пуш в рендер просто
    /// не делается: раньше он уходил в ЧУЖОЙ слот или за границу списка.
    ///
    /// ⚠️ Любой новый вызов `GpuLevel::set_character_*_override` / `character_bone_world` обязан
    /// идти сюда. Без перевода код МОЛЧА работает на картах без пропущенных тел (`h_house`:
    /// 31 = 31) и ломается там, где пропуски есть (`china_town`: 71 против 68) — ровно дефект
    /// живого прогона 2026-08-16, из-за которого фигурка стояла на месте, пока очки действий
    /// списывались и кольцо выделения уезжало на новый гекс.
    #[must_use]
    pub fn drawn_body(&self, placement: usize) -> Option<usize> {
        self.entities.payload(placement).and_then(|body| body.drawn)
    }

    /// **`R4a1`: ЕДИНСТВЕННАЯ дверь к телу — по номеру сущности.**
    ///
    /// `[ДИЗ 0x515C40]` у оригинала «взять сущность по номеру» — это одно чтение слота
    /// (`mov eax,[edx+ecx*4]`), обрамлённое проверкой `id == 0 || id >= 0x100`, которая бросает
    /// исключение. Здесь ровно то же: номер вне массива или пустой слот — паника, а не тихий
    /// возврат чужого тела.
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

    /// Тело по номеру, либо `None` — для номера вне массива и для освободившегося слота.
    #[must_use]
    pub fn try_body(&self, number: usize) -> Option<&PopulationPlacement> {
        Self::body_of(&self.entities, number)
    }

    /// [`Self::try_body`] на запись.
    pub fn try_body_mut(&mut self, number: usize) -> Option<&mut PopulationPlacement> {
        Self::body_of_mut(&mut self.entities, number)
    }

    /// ⛔ **`R4a1`: та же дверь для места, которое заимствует сцену ПО ЧАСТЯМ.**
    ///
    /// [`Self::body_mut`] держит всю сцену, а половине правок тела нужен рядом ещё и другой её
    /// кусок — таблицы предметов, генератор, склад выпавшего. Такое место разбирает `self` на
    /// поля (`let Self { .. } = self`) и приходит сюда с реестром: перевод «номер → тело» и здесь
    /// остаётся ОДНИМ выражением, а не расходится по десятку `payload_mut(n)`.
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
        self.entities
            .payload(number)
            .and_then(|body| body.stance_pools.as_ref())
    }

    /// M8/B3-3: что этот торговец продаёт ([`Body::stock`]). `None` у всех, кто не прилавок, — и
    /// у номера, за которым тела нет вовсе.
    pub(in crate::level::scene) fn body_stock(&self, number: usize) -> Option<&[carried::Carried]> {
        self.entities
            .payload(number)
            .and_then(|body| body.stock.as_deref())
    }

    /// Номер тела с НАИМЕНЬШИМ номером, у которого есть прилавок, — обходом реестра.
    ///
    /// Один вызывающий, и он отладочный ([`Self::debug_open_screen`]): у игры торговец приходит
    /// от клика по телу.
    pub(in crate::level::scene) fn first_trader_with_stock(&self) -> Option<usize> {
        self.entities
            .walk(registry::ANY_KIND, registry::ANY_TEAM, registry::ANY_PLACE)
            .find(|(_, entry)| entry.payload().stock.is_some())
            .map(|(number, _)| number)
    }

    /// [`Self::body_stock`] на запись.
    pub(in crate::level::scene) fn body_stock_mut(
        &mut self,
        number: usize,
    ) -> Option<&mut Vec<carried::Carried>> {
        self.entities
            .payload_mut(number)
            .and_then(|body| body.stock.as_mut())
    }

    /// Текст отказа — один на обе двери, чтобы номер и границы назывались одинаково.
    pub(in crate::level::scene) fn no_such_body(number: usize) -> String {
        format!(
            "тела с номером {number} на карте нет (номера сущностей 1..{})",
            registry::SLOTS
        )
    }

    /// **«Пройти всех» — это ОБХОД РЕЕСТРА**, `walk(0x700, 0xFF, 0x3B0000)`.
    ///
    /// `[ДИЗ 0x50DD1A push 0x3b0000; 0x50DD1F push 0xff]` — три самые широкие маски, то есть «не
    /// сужать»; пределы `0x700`/`0x3B0000` всё равно зашиты в шаг итератора
    /// ([`crate::logic::registry::selects`]). Выдаёт `(номер сущности, тело)` по возрастанию
    /// номера.
    ///
    /// ⛔ Это НЕ перебор списка: у реестра есть дырки от освободившихся номеров, и число слотов
    /// поэтому ничего не значит. Место, где раньше стояло «длина списка тел» как
    /// «сколько тел», считает теперь этот обход.
    ///
    /// `R4a2`: тело берётся ПРЯМО ИЗ ЗАПИСИ, а не вторым обращением по номеру. У оригинала так
    /// же: шаг `sub_513AF0` уже держит указатель на сущность (`[ДИЗ 0x513B02 test ebx,ebx]`), и
    /// разыменование итератора его просто отдаёт. Прежнее `expect("реестр выдал номер, за которым
    /// нет тела")` было единственным местом, где сверялись два хозяина, — сверять стало нечего.
    pub fn bodies(&self) -> impl Iterator<Item = (usize, &PopulationPlacement)> + '_ {
        self.entities
            .walk(registry::ANY_KIND, registry::ANY_TEAM, registry::ANY_PLACE)
            .map(|(number, entry)| (number, entry.payload().placement()))
    }

    /// **`R6`: обход ПРИЦЕЛА и ПУЛИ — узкая маска `(0x700, 0xFF, 0x10000)`** ≙ `sub_5208F0`.
    ///
    /// ⛔ **`sub_5208F0` — единственный, кто сужает третью маску ПРИ ТРОЙКЕ `(0x700, 0xFF, …)`,
    /// а не «единственный во всём корпусе».** Прежняя формулировка стояла здесь и была неверна;
    /// она же стояла в спеке и в отчёте разведки от 22-го, оба уже поправлены. Контрпример снят
    /// дизассемблером:
    ///
    /// ```text
    /// 0x566814  push 0x10000      ; sub_566740 -- выход с уровня
    /// 0x566819  push 4
    /// 0x56681e  push 0x100
    /// 0x56682e  call 0x5205f0     ; begin(0x100, 4, 0x10000)
    /// ```
    ///
    /// То есть `sub_566740` сужает ту же третью маску, но сужает и первые две; узкий «среди
    /// обходов по всем видам и сторонам» — только этот.
    ///
    /// ```text
    /// 0x520cd2  push 0x10000        ; третья маска -- ТОЛЬКО «сама на карте»
    /// 0x520cd7  push 0xff           ; сторону не сужать
    /// 0x520ce2  push 0x700          ; вид не сужать
    /// 0x520ce8  call 0x516550       ; сам реестр
    /// 0x520cef  call 0x5205f0       ; begin(...)
    /// ```
    ///
    /// ⇒ **тело, севшее в носителя, этим обходом не выдаётся**: посадка переключает пару битов
    /// места (`0x10000` ⇄ `0x20000`, [`registry::EntityWord::with_place_in_carrier`]), и запись с
    /// битом `0x20000` пересечения с маской `0x10000` не даёт
    /// ([`registry::selects`], `[ДИЗ 0x513B1C: and eax,ebx; 0x513B1E: test eax,0x3B0000]`).
    /// Оттого у оригинала прицел не наводится на пассажира сквозь корпус, и пуля в него не летит.
    ///
    /// # Четыре отбора внутри цикла — что из них у порта есть, а чего нет
    ///
    /// | # | отбор оригинала | у порта |
    /// |---|---|---|
    /// | ① | `[ДИЗ 0x520D32 call 0x59C750; 0x520D3A cmp [esi+4],eax; je]` — пропустить ИСКЛЮЧЁННЫЙ номер | у вызывающего, `filter` по номеру стрелка |
    /// | ② | `[ДИЗ 0x520D49 push 0x20000; 0x520D50 call 0x5172E0; 0x520D57 jne]` — пропустить бит 17 | **НЕ переносится: ветка мертва**, см. ниже |
    /// | ③ | `[ДИЗ 0x520D5D cmp byte [esi+0x61], al]` — при взведённом бите `0x02` пропустить тело, чья ФИГУРА не показана в мире (адреса второй половины нарочно не цитируются: у порта нет ни поля, ни его писателя) | **подключить нечем**, долг ([`shot::TracerMask::only_visible_bodies`]) |
    /// | ④ | `[ДИЗ 0x520D79 cmp byte [esi+0x65], 0]` — при взведённом бите `0x20` пропустить тело, из глаз которого смотрит камера | у вызывающего: [`Self::update_cursor_pick`], там же адреса самого предиката |
    ///
    /// ⛔ **Сторож ② недостижим, и это доказано, а не предположено.** Единственный писатель обоих
    /// битов места — `sub_51FAD0`, и обе его ветки ставят один бит и тут же снимают другой
    /// (`[ДИЗ 0x51FAEA: or [edx+8],0x20000]` + `[ДИЗ 0x51FAF7: and [eax+8],0xfffeffff]`;
    /// `[ДИЗ 0x51FB00: or [edx+8],0x10000]` + `[ДИЗ 0x51FB0D: and [eax+8],0xfffdffff]`), а
    /// конструктор сущности рождает запись с битом 16 (`[ДИЗ 0x51173C: or eax, 0x10001]`). Скан
    /// всех 10041 функции пакета других писателей битов 16/17 не нашёл
    /// ⇒ запись, прошедшая маску `0x10000`,
    /// бита 17 не несёт НИКОГДА, и переход `0x520D57` не берётся ни разу. Переносить недостижимую
    /// ветку значило бы завести код, которого игра не зовёт.
    ///
    /// ⇒ вместо кода — проверка инварианта:
    /// `logic::registry`, `the_two_place_bits_are_mutually_exclusive_so_the_two_walks_never_overlap`.
    /// Она краснеет ровно на реализации, где биты сделали независимыми, — то есть на той
    /// единственной, при которой сторож ② ожил бы.
    ///
    /// # Кто ходит ЧЕРЕЗ эту дверь, а кто нет
    ///
    /// Узкие (`sub_5208F0`): [`Self::update_cursor_pick`] (`sub_55D980` → `sub_4993C0(103)`) и
    /// [`Self::fire_one_bullet`] (`sub_5BDE90` → `sub_4993C0(128)`, `[ДИЗ 0x5BDEC6: push 0x80]`).
    /// Все прочие вызывающие [`Self::bodies`] остаются на широкой маске — их **34** в игровом коде
    /// этого модуля (считано `.bodies()` до `mod tests`, `R6`, 2026-08-25). Три из них спрашивают
    /// «кто стоит на линии» ДО выстрела, и у каждой в её собственном доке сказано, почему маска
    /// там широкая.
    ///
    /// ⚠️ **У пули сужение сегодня наблюдаемого поведения не меняет, и молчать об этом нельзя.**
    /// Луч выстрела порт ведёт на уровне глаз, а цилиндр наведения тела вдвое ниже, так что на
    /// ровной земле трассировка не находит на линии НИКОГО — ни пешего, ни пассажира (разбор и
    /// числа — [`Self::fire_one_bullet`]). ⇒ дверь сузили правильно, но входить в неё пока некому;
    /// станет видно после починки геометрии. Проверка `R6` этого не ловит нарочно: помеха в ней
    /// поднята на высоту луча руками.
    pub fn bodies_on_map(&self) -> impl Iterator<Item = (usize, &PopulationPlacement)> + '_ {
        self.entities
            .walk(
                registry::ANY_KIND,
                registry::ANY_TEAM,
                registry::PLACE_ON_MAP,
            )
            .map(|(number, entry)| (number, entry.payload().placement()))
    }

    /// Номера всех тел карты, тем же обходом, что и [`Self::bodies`] — для места, которому нужен
    /// один номер, а тело оно возьмёт потом (в том числе через `&mut self`).
    pub fn body_numbers(&self) -> impl Iterator<Item = usize> + '_ {
        self.entities
            .walk(registry::ANY_KIND, registry::ANY_TEAM, registry::ANY_PLACE)
            .map(|(number, _)| number)
    }

    /// ⛔ **Всё, что сцена держит С КЛЮЧОМ-НОМЕРОМ и что не переживает освобождение слота.**
    ///
    /// `[ДИЗ 0x51F5C2..0x51F5CD]` удаление из реестра обнуляет слот и тут же зовёт удаляющий
    /// деструктор (`mov dword [eax+edx*4], 0`, затем `mov eax,[ecx]; push 1; call [eax]`) — у
    /// движка сущности после этого нет вовсе. `[ДИЗ 0x516EB7..0x516ECC]` а номер живёт дальше:
    /// добавление отдаёт ПЕРВЫЙ СВОБОДНЫЙ слот, то есть номер освободившегося тела достаётся
    /// следующему созданному. У оригинала наследовать нечего — всё перечисленное ниже
    /// порт-стороннее (у движка это поля самой сущности либо их нет вовсе), и ключ у него общий
    /// с новым жильцом слота.
    ///
    /// ⚡ Достижимо КАЖДЫЙ ХОД: на `china_town` `_bus_turn.act` по `on_start_turn` делает
    /// `disappear` двух автобусов и `spawnz` двух новых, так что номера переиспользуются каждый
    /// ход.
    ///
    /// ⛔ **Это ПОЛНЫЙ список, и он обязан таким оставаться.** Заводя новое хранилище с
    /// ключом-номером, дописывай сюда: пропущенное отдаёт новому телу чужую память — точку
    /// патруля, запомненного врага, чужого бойца отряда, чужой прилавок.
    ///
    /// | что | чем было бы наследование |
    /// |---|---|
    /// | [`Self::facing_pushes`] | разовый доворот от прежнего жильца |
    /// | [`Self::refused_selection_diagnostics`] | чужая строка отказа выделения |
    /// | [`Self::sweep_origin`] | чужая точка отсчёта поворота |
    /// | дерево поведения ([`turn_ring::TurnRing::forget_body`]) | чужой лист ИИ либо «уже отходил» |
    /// | [`crate::logic::squad::SquadMember::body`] | поза чужого тела уехала бы на другую карту |
    /// | [`Self::trade_with`] | открытый экран торговли показал бы прилавок нового жильца |
    /// | [`Self::active_shot`] (стрелок) | остаток очереди пуль стрелял бы из нового жильца |
    /// | [`Self::pending_shot_action`] | разовый заказ клипа выстрела уехал бы новому жильцу |
    /// | [`Self::active_rotation`] | новый жилец крутился бы и платил за это своими очками хода |
    /// | [`Self::active_movement`] | новый жилец продолжал бы чужой маршрут |
    /// | [`Self::pending_use`] (оба номера) | подход открыл бы прилавок чужого тела |
    /// | [`Self::script_move_tickets`] | скриптовая походка прежнего жильца легла бы на нового |
    /// | [`Self::cursor_pick_dirty`] | кэш наведения показывал бы подсказку над исчезнувшим телом |
    /// | [`Camera::attached_body`] | камера смотрела бы из глаз НОВОГО жильца слота, а курсор молча перестал бы его ловить |
    ///
    /// [`Self::selected`] чистится отдельно, у своего вызывающего: там не множество, а один номер,
    /// и его сброс — часть самого глагола ([`GameScene::disappear`]).
    ///
    /// # `R4e`: четыре хранилища, до которых дверь не дотягивалась
    ///
    /// **Стрелок ([`Self::active_shot`]) — у оригинала УКАЗАТЕЛЬ, и это не перенесённый дефект, а
    /// свой.** `[ДИЗ 0x5BA702..0x5BA712]` очередь пуль (`sub_5BA6B0`) каждый тик спрашивает
    /// `push ebx; call 0x523a40` и при отказе делает `cmove ebx, ecx` — обнуляет исполнителя;
    /// `[ДИЗ 0x523A90: cmp esi, [edx]]` сам `sub_523A40` ищет в реестре ИМЕННО ЭТОТ УКАЗАТЕЛЬ, так
    /// что слот, занятый кем-то другим, честно отвечает «мёртв». ⇒ у оригинала остаток очереди на
    /// переиспользованном номере никуда не уезжает, а у порта уехал бы: [`ActiveShot`] держит
    /// стрелка номером. Номером у оригинала держится ТОЛЬКО цель записи очереди вида 3
    /// (`[ДИЗ 0x5BA715: cmp [edi+0x50], 3]`, `[ДИЗ 0x5BA71B: push [edi+0x3c]]` → `sub_515C40`,
    /// проверка лишь «слот не пуст») — вот ЭТО перенесённый дефект, и цель здесь нарочно не
    /// трогается.
    ///
    /// **Скриптовое движение живёт вне сцены, и дверь до него дотянулась.** `[ДИЗ 0x633A11..0x633A19]`
    /// `PoL::MovePersonAct::start` подписывает свою вторую базу (`EntityObserver`, `act+8`) на
    /// САМОГО ходока с кодом **6** (`lea eax,[esi+8]; push 6; push eax; call 0x514900`), а
    /// `[ДИЗ 0x518BD0..0x518BD8]` выбывание сущности рассылает код 6 её же подписчикам. Слот 1
    /// этого наблюдателя `[ДИЗ 0x6336A0..0x6336DE]` отписывается и **обнуляет `act+68`/`act+72`** —
    /// свои ссылки на ходока; а `[ПСК 0x633AB0]` `update` восстанавливает походку только внутри
    /// `if (*(this+68) != 0)`. ⇒ у оригинала походка погибшего НЕ возвращается никому.
    ///
    /// ⛔ **Рассылкой это перенести нельзя, и вот почему.** Порт-сторона акта сидит в очереди
    /// кампании ([`crate::logic::pol::runtime`]), а очередь эта — заимствование на время тика:
    /// `disappear` вызывается ИЗ неё, и второе `runtime::with` изнутри неё роняет игру
    /// (`with` документирован как неперевходимый). Поэтому гашение стоит на стороне сцены, в
    /// [`Self::script_move_tickets`]: акт возвращает походку не сам, а через
    /// [`Self::script_restore_gait`], и вот у неё-то право это сделать здесь и отбирают. Наблюдаемо
    /// это то же самое, что обнулённый `act+68` — походку не получает никто.
    ///
    /// **[`Self::pending_use`] и [`Self::active_rotation`]** — порт-сторонние (у оригинала это поля
    /// `EntityUseManager` и `RotateActivity`, и оба объекта умирают вместе с сущностью), поэтому
    /// снимаются здесь по общему правилу двери.
    ///
    /// **[`Self::cursor_pick_dirty`]** — кэш, а не память: `[ДИЗ 0x5208F0]` трассировка оригинала
    /// идёт ОБХОДОМ реестра и кэша не имеет вовсе, так что у него ответ протухнуть не может.
    /// У порта — может, и до первого движения мыши владелец видел бы подсказку над телом, которого
    /// в реестре уже нет.
    ///
    /// # `R6`: камера вида из глаз держит НОМЕР и до этой двери не дотягивалась
    ///
    /// [`Camera::attached_body`] — это номер тела, и [`Self::drive_person_camera`] сама объявляет
    /// единственной причиной выхода из режима «тело покинуло население». Но проверяет она это на
    /// КАЖДОМ кадре запросом по НОМЕРУ: слот, который успел занять новый жилец с непустой костью
    /// `view_bone`, отвечает «тело есть», и камера остаётся прикреплённой к ЧУЖОМУ телу. Задача
    /// `R6` цену этой гонки подняла — теперь тот же номер выбрасывает тело из кандидатов курсора
    /// ([`Self::update_cursor_pick`], предикат ④), так что новый жилец слота ещё и молча перестал
    /// бы ловиться наведением.
    ///
    /// ⇒ гасится здесь, тем же вызовом, что и кнопка «глаза» ([`Camera::detach_from_person`]).
    /// ⚡ Достижимо КАЖДЫЙ ХОД: на `china_town` `_bus_turn.act` снимает и ставит тела каждый ход.
    pub(in crate::level::scene) fn forget_body_number(&mut self, number: usize) {
        self.facing_pushes.remove(&number);
        self.refused_selection_diagnostics.remove(&number);
        self.sweep_origin.remove(&number);
        // Непоставленное «кончились мувпоинты» прежнего тела не
        // достаётся новому жильцу номера (см. [`Self::move_point_interruptions`]).
        self.move_point_interruptions.remove(&number);
        // `R4a2b`, пункт 1: дерево поведения адресует лист НОМЕРОМ, и без этого новое тело
        // получало бы чужой узел (или «уже отходил» и не ходило бы вовсе).
        self.turn_ring.forget_body(number);
        // `R4a2b`, пункт 2: боец отряда связан с телом номером, а не порядком
        // ([`crate::logic::squad::SquadMember::body`]). Номер, за которым тела больше нет, обязан
        // сняться здесь же: иначе `Squad::adopt_poses` найдёт по нему НОВОГО жильца слота и увезёт
        // на следующую карту его позу. Сам боец в списке остаётся — отряд `disappear` не
        // распускает, ему просто нечего показывать на этой карте.
        for member in &mut self.squad.members {
            if member.body == Some(number) {
                member.body = None;
            }
        }
        // `R4a2b`, пункт 3: прилавок лежит внутри записи, и вместе с записью он исчез, — а
        // номер партнёра остался бы, и открытый экран стал бы показывать товар нового жильца.
        if self.trade_with == Some(number) {
            self.trade_with = None;
        }
        // `R4e`, пункт 1: СТРЕЛОК. Цель записи очереди остаётся номером нарочно — см. док.
        if self
            .active_shot
            .as_ref()
            .is_some_and(|shot| shot.activity.shooter == number)
        {
            self.active_shot = None;
        }
        // Разовый пуш той же очереди ([`Self::pending_shot_action`]): он адресован НОМЕРУ, а номер
        // сейчас уйдёт. Снимается отдельной проверкой, а не внутри ветки выше: пуш переживает свою
        // очередь на кадр — его потребляет [`Self::render`], — и завязывать одно на другое значило
        // бы держать в голове их порядок.
        if self
            .pending_shot_action
            .is_some_and(|(index, ..)| index == number)
        {
            self.pending_shot_action = None;
        }
        // `R4e`, пункт 4: поворот. `Self::advance_active_rotation` списывает очки хода тому, чей
        // номер здесь записан, — то есть новому жильцу слота.
        if self
            .active_rotation
            .as_ref()
            .is_some_and(|rotation| rotation.index == number)
        {
            self.active_rotation = None;
        }
        // `R4e`: и ходьба. Смерть гасит её у себя (там же взводится разовый `Action::Stay`), а
        // вот `disappear` до `R4e` не гасил ничем: маршрут прежнего жильца доехал бы новому.
        if self
            .active_movements
            .iter()
            .any(|active| active.index == number)
        {
            self.active_movements
                .retain(|active| active.index != number);
        }
        // `R4e`, пункт 3: подход. Держит ДВА номера, и наследование любого из них открывает
        // прилавок чужого тела.
        if self
            .pending_use
            .is_some_and(|pending| pending.actor == number || pending.target == number)
        {
            self.pending_use = None;
        }
        // Отложенный взлом держит те же два номера и наследуется так же — освободившийся номер
        // иначе взломал бы чужое тело.
        if self
            .pending_hack
            .is_some_and(|pending| pending.actor == number || pending.target == number)
        {
            self.pending_hack = None;
        }
        // Отложенная посадка — то же наследование: освободившийся номер иначе «сел» бы
        // в машину (или в неё сел бы ушедший пассажир заново).
        if self
            .pending_shipment
            .is_some_and(|pending| pending.passenger == number || pending.carrier == number)
        {
            self.pending_shipment = None;
        }
        // `R4e`, пункт 2: скриптовое движение. Само сохранённое значение лежит в акте, ВНЕ
        // сцены, — но возвращает его сцена, и здесь у неё отбирают право это сделать.
        self.script_move_tickets.remove(&number);
        // `R4e`, пункт 5: кэш наведения. Без этого подсказка над свежим трупом висела бы до
        // первого движения мыши.
        self.cursor_pick_dirty = true;
        // `R6`: камера вида из глаз — разбор в доке двери, раздел про `Camera::attached_body`.
        if self.camera.attached_body() == Some(number) {
            let destination = self
                .person_camera_return
                .take()
                .unwrap_or_else(|| self.camera.pose());
            self.camera.detach_from_person(destination);
        }
        // `N2`: и ПАССАЖИРЫ. Поле «носитель» у оригинала — указатель (`sub_515EE0`), у порта
        // номер, и вот здесь эти два способа расходятся: слот носителя сейчас освободится, и
        // первый же созданный получит тот же номер — а пассажир по номеру «сидел» бы уже в нём.
        // Высадка ставит им обратно бит `0x10000`, то есть возвращает их обходам «на карте».
        let orphans: Vec<usize> = self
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

    /// `R3`: общий список сущностей — [`Self::entities`], только на чтение.
    ///
    /// **`R8`: реестр живёт в держателе ВЕСЬ ЗАПУСК** ([`super::entities`], ≙ ленивый статик
    /// `0x516550`), сцена держит его в аренду; через смену карты переживает отряд — теми же
    /// записями и с теми же номерами.
    ///
    /// Номер слота есть номер сущности и он же номер тела ([`Self::body`]). Отдаётся наружу
    /// затем, что иначе проводку реестра нечем проверить: у него пока нет ни одного видимого на
    /// экране следствия.
    #[must_use]
    pub fn entities(&self) -> &registry::Registry<Body> {
        &self.entities
    }

    /// Has this body's HP pool run out?
    ///
    /// `false` for a body this port tracks no health for at all (a vehicle, a trader) -- that is a
    /// DIFFERENT statement from "at zero HP" ([`PopulationPlacement::health`]'s own doc), and
    /// treating it as dead would take every vehicle out of the game.
    ///
    /// ⚠️ Every "is it still in the game" gate asks [`Self::is_gone`] instead. С `R4a2` эти двое
    /// отвечают одно и то же (исчезнувшего тела больше не бывает), и остаются они врозь потому,
    /// что спрашивают разное: здесь — смерть, там — «может ли это тело ещё действовать».
    #[must_use]
    pub(in crate::level::scene) fn is_dead(&self, index: usize) -> bool {
        self.try_body(index)
            .and_then(|placement| placement.health)
            .is_some_and(|health| health.is_dead())
    }

    /// **Is this body out of the game** — тела по этому номеру НЕТ, либо оно мертво.
    ///
    /// This is the one predicate every "is it still in the game" check goes through: selection,
    /// firing (as shooter and as target), the move-point refill, the AI's own roster, hex
    /// occupancy and the turn-start body count. Before it existed each of those decided for itself,
    /// and most of them decided wrong.
    ///
    /// **`R4a2`: «тела нет» отвечает ДА, и это не новое поведение, а прежнее.** До задачи
    /// исчезнувшее тело лежало в своём слоте помеченным, и предикат отвечал «да» через пометку;
    /// теперь тела в слоте нет вовсе, и ответ обязан остаться тем же. Отвечай он «нет»,
    /// вызывающий-гейт (`if is_gone(n) { return; }`) прошёл бы дальше и упал бы на [`Self::body`],
    /// который по несуществующему номеру паникует.
    ///
    /// ⚠️ Не путать с [`Self::is_dead`]: тот про смерть, и по несуществующему номеру отвечает
    /// `false` нарочно — исчезновение убийством не является (`recon-script-09` §5).
    #[must_use]
    pub fn is_gone(&self, index: usize) -> bool {
        self.try_body(index).is_none() || self.is_dead(index)
    }

    /// The body a `give(item)` with no second argument hands the item to — the FIRST body of the
    /// player's own team, in walk order.
    ///
    /// ≙ `sub_5C6B40()`, the third and last of `PoL::GiveItemsAct`'s target lookups ("the player").
    /// ⚠️ The middle one — the conversation's current interlocutor, `sub_6349C0()` — has no port
    /// equivalent at all (the conversation tract is session E), which is stated in
    /// [`super::super::logic::pol::act_world`]'s own doc: an empty second argument therefore means
    /// the player here and nothing else.
    pub(in crate::level::scene) fn player_body(&self) -> Option<usize> {
        self.experience_recipients().first().copied()
    }

    /// The body carrying this `sys_name`, or `None` — ≙ `sub_5C6A50(name)`, the registry lookup
    /// every entity verb of the script opens with. Bodies already out of the game are skipped,
    /// because the original's registry does not hold them.
    ///
    /// ⚠️ **`R4a1b`: «первое совпадение в порядке расстановки» — снятая правда.** Первое — по
    /// возрастанию НОМЕРА, потому что [`Self::bodies`] обходит реестр (`[ДИЗ 0x513AF0]` — шаг это
    /// `+1` слот с пропуском пустых). На чистой загрузке это то же самое, а после `disappear` +
    /// `spawnz` — уже нет: освободившийся номер достаётся новому телу, и оно отвечает раньше
    /// соседей. Это шаг К оригиналу; расхождение записано в
    pub(in crate::level::scene) fn body_by_sys_name(&self, sys_name: &str) -> Option<usize> {
        self.bodies()
            .find(|&(index, placement)| placement.sys_name == sys_name && !self.is_gone(index))
            .map(|(index, _)| index)
    }

    /// Где тело стоит ПРЯМО СЕЙЧАС — та же оговорка, что у
    /// [`ScriptWorld::entity_position`](crate::logic::pol::world::ScriptWorld::entity_position):
    /// идущее тело живёт на [`ActiveMovement::body`], а его [`PopulationPlacement::position`]
    /// дописывается только по концу ходьбы.
    pub(in crate::level::scene) fn entity_world_position(&self, index: usize) -> Option<[f32; 3]> {
        if let Some(active) = self.active_movements.iter().find(|a| a.index == index) {
            return Some(active.body.position().to_array());
        }
        self.try_body(index).map(|placement| placement.position)
    }
}
