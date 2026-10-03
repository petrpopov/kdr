//! Реестр тел: доступ к телам, номера, снимок реестра.

use crate::level::scene::*;

impl GameScene {
    /// ⛔ Единственный переводчик «тело» → «нарисованное тело» ([`Self::drawn_body`]). `None` — тело не рисуется вовсе (торговец, несобравшийся скин): пуш в рендер не делается (раньше уходил в ЧУЖОЙ слот или за границу списка).
    /// ⚠️ Любой новый вызов `GpuLevel::set_character_*_override` / `character_bone_world` обязан идти сюда: без перевода код МОЛЧА работает на картах без пропущенных тел (`h_house`: 31 = 31) и ломается там, где пропуски есть (`china_town`: 71 против 68) — фигурка стояла на месте, пока очки списывались и кольцо выделения уезжало на новый гекс.
    #[must_use]
    pub fn drawn_body(&self, placement: usize) -> Option<usize> {
        self.entities.payload(placement).and_then(|body| body.drawn)
    }

    /// `R4a1`: ЕДИНСТВЕННАЯ дверь к телу — по номеру сущности. `[ДИЗ 0x515C40]` «взять сущность по номеру» у оригинала — одно чтение слота (`mov eax,[edx+ecx*4]`) с проверкой `id == 0 || id >= 0x100`, бросающей исключение. Здесь то же: номер вне массива или пустой слот — паника, а не тихий возврат чужого тела.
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
        Self::body_of(&self.entities, number)
    }

    /// [`Self::try_body`] на запись.
    pub fn try_body_mut(&mut self, number: usize) -> Option<&mut PopulationPlacement> {
        Self::body_of_mut(&mut self.entities, number)
    }

    /// `R4a1`: та же дверь для места, которое заимствует сцену ПО ЧАСТЯМ. [`Self::body_mut`] держит всю сцену, а половине правок тела нужны ещё таблицы предметов, генератор, склад выпавшего: такое место разбирает `self` на поля (`let Self { .. } = self`) и приходит сюда с реестром — перевод «номер → тело» остаётся ОДНИМ выражением, а не расходится по десятку `payload_mut(n)`.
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

    /// Что торговец продаёт ([`Body::stock`]); `None` у всех, кто не прилавок, и у номера без тела.
    pub(in crate::level::scene) fn body_stock(&self, number: usize) -> Option<&[carried::Carried]> {
        self.entities
            .payload(number)
            .and_then(|body| body.stock.as_deref())
    }

    /// Номер тела с НАИМЕНЬШИМ номером, у которого есть прилавок, — обходом реестра. Один вызывающий, отладочный ([`Self::debug_open_screen`]): у игры торговец приходит от клика по телу.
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

    /// Текст отказа — один на обе двери: номер и границы называются одинаково.
    pub(in crate::level::scene) fn no_such_body(number: usize) -> String {
        format!(
            "тела с номером {number} на карте нет (номера сущностей 1..{})",
            registry::SLOTS
        )
    }

    /// «Пройти всех» — ОБХОД РЕЕСТРА, `walk(0x700, 0xFF, 0x3B0000)`. `[ДИЗ 0x50DD1A push 0x3b0000; 0x50DD1F push 0xff]` — три самые широкие маски («не сужать»); пределы `0x700`/`0x3B0000` всё равно зашиты в шаг итератора ([`crate::logic::registry::selects`]). Выдаёт `(номер сущности, тело)` по возрастанию номера.
    /// ⛔ Не перебор списка: у реестра дырки от освободившихся номеров, число слотов ничего не значит; «сколько тел» считает этот обход.
    /// `R4a2`: тело берётся ПРЯМО ИЗ ЗАПИСИ, не вторым обращением по номеру: у оригинала шаг `sub_513AF0` уже держит указатель на сущность (`[ДИЗ 0x513B02 test ebx,ebx]`), разыменование итератора его отдаёт. Прежний `expect("реестр выдал номер, за которым нет тела")` был единственным местом сверки двух хозяев — сверять стало нечего.
    pub fn bodies(&self) -> impl Iterator<Item = (usize, &PopulationPlacement)> + '_ {
        self.entities
            .walk(registry::ANY_KIND, registry::ANY_TEAM, registry::ANY_PLACE)
            .map(|(number, entry)| (number, entry.payload().placement()))
    }

    /// `R6`: обход ПРИЦЕЛА и ПУЛИ — узкая маска `(0x700, 0xFF, 0x10000)` ≙ `sub_5208F0`.
    /// ⛔ `sub_5208F0` — единственный, кто сужает третью маску ПРИ ТРОЙКЕ `(0x700, 0xFF, …)`, а не «единственный во всём корпусе» (прежняя формулировка была неверна). Контрпример дизассемблера:
    /// ```text
    /// 0x566814  push 0x10000      ; sub_566740 -- выход с уровня
    /// 0x566819  push 4
    /// 0x56681e  push 0x100
    /// 0x56682e  call 0x5205f0     ; begin(0x100, 4, 0x10000)
    /// ```
    /// `sub_566740` сужает ту же третью маску, но и первые две; узкий «среди обходов по всем видам и сторонам» — только этот.
    /// ```text
    /// 0x520cd2  push 0x10000        ; третья маска -- ТОЛЬКО «сама на карте»
    /// 0x520cd7  push 0xff           ; сторону не сужать
    /// 0x520ce2  push 0x700          ; вид не сужать
    /// 0x520ce8  call 0x516550       ; сам реестр
    /// 0x520cef  call 0x5205f0       ; begin(...)
    /// ```
    /// ⇒ тело, севшее в носителя, этим обходом НЕ выдаётся: посадка переключает пару битов места (`0x10000` ⇄ `0x20000`, [`registry::EntityWord::with_place_in_carrier`]), и запись с битом `0x20000` с маской `0x10000` не пересекается ([`registry::selects`], `[ДИЗ 0x513B1C: and eax,ebx; 0x513B1E: test eax,0x3B0000]`).
    /// Оттого у оригинала прицел не наводится на пассажира сквозь корпус, и пуля в него не летит.
    ///
    /// # Четыре отбора внутри цикла — что из них у порта есть
    ///
    /// | # | отбор оригинала | у порта |
    /// |---|---|---|
    /// | ① | `[ДИЗ 0x520D32 call 0x59C750; 0x520D3A cmp [esi+4],eax; je]` — пропустить ИСКЛЮЧЁННЫЙ номер | у вызывающего, `filter` по номеру стрелка |
    /// | ② | `[ДИЗ 0x520D49 push 0x20000; 0x520D50 call 0x5172E0; 0x520D57 jne]` — пропустить бит 17 | **НЕ переносится: ветка мертва**, см. ниже |
    /// | ③ | `[ДИЗ 0x520D5D cmp byte [esi+0x61], al]` — при бите `0x02` пропустить тело, чья ФИГУРА не показана в мире (адреса второй половины не цитируются: у порта нет ни поля, ни писателя) | **подключить нечем**, долг ([`shot::TracerMask::only_visible_bodies`]) |
    /// | ④ | `[ДИЗ 0x520D79 cmp byte [esi+0x65], 0]` — при бите `0x20` пропустить тело, из глаз которого смотрит камера | у вызывающего: [`Self::update_cursor_pick`], там же адреса предиката |
    ///
    /// ⛔ Сторож ② недостижим — доказано: единственный писатель обоих битов места — `sub_51FAD0`, обе его ветки ставят один бит и тут же снимают другой (`[ДИЗ 0x51FAEA: or [edx+8],0x20000]` + `[ДИЗ 0x51FAF7: and [eax+8],0xfffeffff]`; `[ДИЗ 0x51FB00: or [edx+8],0x10000]` + `[ДИЗ 0x51FB0D: and [eax+8],0xfffdffff]`),
    /// конструктор сущности рождает запись с битом 16 (`[ДИЗ 0x51173C: or eax, 0x10001]`); скан всех 10041 функций пакета других писателей битов 16/17 не нашёл ⇒ запись, прошедшая маску `0x10000`, бита 17 не несёт НИКОГДА, переход `0x520D57` не берётся. Переносить недостижимую ветку значило бы заводить код, которого игра не зовёт.
    /// Вместо кода — проверка инварианта `logic::registry`, `the_two_place_bits_are_mutually_exclusive_so_the_two_walks_never_overlap`: краснеет ровно на реализации, где биты сделаны независимыми, — единственной, при которой сторож ② ожил бы.
    ///
    /// # Кто ходит ЧЕРЕЗ эту дверь
    ///
    /// Узкие (`sub_5208F0`): [`Self::update_cursor_pick`] (`sub_55D980` → `sub_4993C0(103)`) и [`Self::fire_one_bullet`] (`sub_5BDE90` → `sub_4993C0(128)`, `[ДИЗ 0x5BDEC6: push 0x80]`). Все прочие вызывающие [`Self::bodies`] остаются на широкой маске — их **34** в игровом коде модуля (считано `.bodies()` до `mod tests`).
    /// Три из них спрашивают «кто стоит на линии» ДО выстрела, и в доке каждой сказано, почему маска широкая.
    /// ⚠️ У пули сужение сегодня поведения не меняет: луч выстрела порт ведёт на уровне глаз, цилиндр наведения тела вдвое ниже, на ровной земле трассировка не находит на линии НИКОГО — ни пешего, ни пассажира ([`Self::fire_one_bullet`]). Дверь сужена правильно, но входить в неё пока некому; станет видно после починки геометрии (проверка `R6` этого не ловит нарочно: помеха поднята на высоту луча руками).
    pub fn bodies_on_map(&self) -> impl Iterator<Item = (usize, &PopulationPlacement)> + '_ {
        self.entities
            .walk(
                registry::ANY_KIND,
                registry::ANY_TEAM,
                registry::PLACE_ON_MAP,
            )
            .map(|(number, entry)| (number, entry.payload().placement()))
    }

    /// Номера всех тел карты тем же обходом, что [`Self::bodies`] — для места, которому нужен один номер, а тело оно возьмёт потом (в том числе через `&mut self`).
    pub fn body_numbers(&self) -> impl Iterator<Item = usize> + '_ {
        self.entities
            .walk(registry::ANY_KIND, registry::ANY_TEAM, registry::ANY_PLACE)
            .map(|(number, _)| number)
    }

    /// ⛔ Всё, что сцена держит С КЛЮЧОМ-НОМЕРОМ и что не переживает освобождение слота. `[ДИЗ 0x51F5C2..0x51F5CD]` удаление из реестра обнуляет слот и зовёт удаляющий деструктор (`mov dword [eax+edx*4], 0`, затем `mov eax,[ecx]; push 1; call [eax]`) — сущности после этого нет вовсе.
    /// `[ДИЗ 0x516EB7..0x516ECC]` номер живёт дальше: добавление отдаёт ПЕРВЫЙ СВОБОДНЫЙ слот, номер освободившегося тела достаётся следующему созданному. У оригинала наследовать нечего: всё ниже — порт-стороннее (у движка поля сущности либо их нет), ключ общий с новым жильцом.
    /// ⚡ Достижимо КАЖДЫЙ ХОД: на `china_town` `_bus_turn.act` по `on_start_turn` делает `disappear` двух автобусов и `spawnz` двух новых — номера переиспользуются каждый ход.
    /// ⛔ Это ПОЛНЫЙ список, и он обязан таким оставаться: заводя хранилище с ключом-номером, дописывай сюда, пропущенное отдаёт новому телу чужую память — точку патруля, запомненного врага, чужого бойца отряда, чужой прилавок.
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
    /// [`Self::selected`] чистится отдельно, у своего вызывающего: там один номер, и сброс — часть глагола ([`GameScene::disappear`]).
    ///
    /// # `R4e`: четыре хранилища, до которых дверь не дотягивалась
    ///
    /// Стрелок ([`Self::active_shot`]) у оригинала — УКАЗАТЕЛЬ, и это свой дефект порта, не перенесённый: `[ДИЗ 0x5BA702..0x5BA712]` очередь пуль (`sub_5BA6B0`) каждый тик спрашивает `push ebx; call 0x523a40` и при отказе делает `cmove ebx, ecx` — обнуляет исполнителя;
    /// `[ДИЗ 0x523A90: cmp esi, [edx]]` `sub_523A40` ищет в реестре ИМЕННО ЭТОТ УКАЗАТЕЛЬ, так что слот, занятый кем-то другим, честно отвечает «мёртв» ⇒ у оригинала остаток очереди на переиспользованном номере не уезжает, у порта уехал бы ([`ActiveShot`] держит стрелка номером).
    /// Номером у оригинала держится ТОЛЬКО цель записи очереди вида 3 (`[ДИЗ 0x5BA715: cmp [edi+0x50], 3]`, `[ДИЗ 0x5BA71B: push [edi+0x3c]]` → `sub_515C40`, проверка лишь «слот не пуст») — это перенесённый дефект, цель здесь нарочно не трогается.
    /// Скриптовое движение живёт вне сцены: `[ДИЗ 0x633A11..0x633A19]` `PoL::MovePersonAct::start` подписывает свою вторую базу (`EntityObserver`, `act+8`) на САМОГО ходока с кодом **6** (`lea eax,[esi+8]; push 6; push eax; call 0x514900`), `[ДИЗ 0x518BD0..0x518BD8]` выбывание рассылает код 6 её подписчикам.
    /// Слот 1 наблюдателя `[ДИЗ 0x6336A0..0x6336DE]` отписывается и **обнуляет `act+68`/`act+72`** — свои ссылки на ходока; `[ПСК 0x633AB0]` `update` восстанавливает походку только при `*(this+68) != 0` ⇒ походка погибшего не возвращается никому.
    /// ⛔ Рассылкой это не перенести: порт-сторона акта сидит в очереди кампании ([`crate::logic::pol::runtime`]) — заимствование на время тика, `disappear` зовётся ИЗ неё, второй `runtime::with` изнутри роняет игру (не перевходим). Поэтому гашение — на стороне сцены, в [`Self::script_move_tickets`]: акт возвращает походку через [`Self::script_restore_gait`], и право это сделать здесь отбирается. Наблюдаемо то же, что обнулённый `act+68`.
    /// [`Self::pending_use`] и [`Self::active_rotation`] — порт-сторонние (у оригинала поля `EntityUseManager` и `RotateActivity`, объекты умирают с сущностью): снимаются по общему правилу двери.
    /// [`Self::cursor_pick_dirty`] — кэш, не память: `[ДИЗ 0x5208F0]` трассировка оригинала идёт ОБХОДОМ реестра без кэша, ответ протухнуть не может; у порта может, и до первого движения мыши владелец видел бы подсказку над телом, которого уже нет.
    ///
    /// # `R6`: камера вида из глаз держит НОМЕР
    ///
    /// [`Camera::attached_body`] — номер тела, [`Self::drive_person_camera`] сама объявляет единственной причиной выхода из режима «тело покинуло население», но проверяет на КАЖДОМ кадре запросом по НОМЕРУ: слот, который занял новый жилец с непустой `view_bone`, отвечает «тело есть», и камера остаётся прикреплённой к ЧУЖОМУ телу.
    /// `R6` поднял цену гонки: тот же номер выбрасывает тело из кандидатов курсора ([`Self::update_cursor_pick`], предикат ④), и новый жилец слота молча перестал бы ловиться наведением. ⇒ гасится здесь тем же вызовом, что кнопка «глаза» ([`Camera::detach_from_person`]).
    /// ⚡ Достижимо КАЖДЫЙ ХОД: на `china_town` `_bus_turn.act` снимает и ставит тела каждый ход.
    pub(in crate::level::scene) fn forget_body_number(&mut self, number: usize) {
        self.facing_pushes.remove(&number);
        self.refused_selection_diagnostics.remove(&number);
        self.sweep_origin.remove(&number);
        // Непоставленное «кончились мувпоинты» прежнего тела не достаётся новому жильцу номера ([`Self::move_point_interruptions`]).
        self.move_point_interruptions.remove(&number);
        // `R4a2b`: дерево поведения адресует лист НОМЕРОМ; без этого новое тело получало бы чужой узел (или «уже отходил» и не ходило бы вовсе).
        self.turn_ring.forget_body(number);
        // `R4a2b`: боец отряда связан с телом номером, а не порядком ([`crate::logic::squad::SquadMember::body`]); номер без тела снимается здесь же — иначе `Squad::adopt_poses` нашёл бы по нему НОВОГО жильца слота и увёз бы на следующую карту его позу. Сам боец в списке остаётся: отряд `disappear` не распускает, ему просто нечего показывать на этой карте.
        for member in &mut self.squad.members {
            if member.body == Some(number) {
                member.body = None;
            }
        }
        // `R4a2b`: прилавок лежит внутри записи и исчез вместе с ней, а номер партнёра остался бы — открытый экран показывал бы товар нового жильца.
        if self.trade_with == Some(number) {
            self.trade_with = None;
        }
        // `R4e`: СТРЕЛОК. Цель записи очереди остаётся номером нарочно (док двери).
        if self
            .active_shot
            .as_ref()
            .is_some_and(|shot| shot.activity.shooter == number)
        {
            self.active_shot = None;
        }
        // Разовый пуш той же очереди ([`Self::pending_shot_action`]) адресован НОМЕРУ, а номер уйдёт. Снимается отдельной проверкой: пуш переживает свою очередь на кадр (потребляет [`Self::render`]), и завязывать одно на другое значило бы держать в голове их порядок.
        if self
            .pending_shot_action
            .is_some_and(|(index, ..)| index == number)
        {
            self.pending_shot_action = None;
        }
        // `R4e`: поворот. `Self::advance_active_rotation` списывает очки хода тому, чей номер записан, — новому жильцу слота.
        if self
            .active_rotation
            .as_ref()
            .is_some_and(|rotation| rotation.index == number)
        {
            self.active_rotation = None;
        }
        // `R4e`: ходьба. Смерть гасит её у себя (там же взводится разовый `Action::Stay`), а `disappear` ничем: маршрут прежнего жильца доехал бы новому.
        if self
            .active_movements
            .iter()
            .any(|active| active.index == number)
        {
            self.active_movements
                .retain(|active| active.index != number);
        }
        // `R4e`: подход держит ДВА номера, наследование любого открывает прилавок чужого тела.
        if self
            .pending_use
            .is_some_and(|pending| pending.actor == number || pending.target == number)
        {
            self.pending_use = None;
        }
        // Отложенный взлом держит те же два номера и наследуется так же: освободившийся номер иначе взломал бы чужое тело.
        if self
            .pending_hack
            .is_some_and(|pending| pending.actor == number || pending.target == number)
        {
            self.pending_hack = None;
        }
        // Отложенная посадка — то же наследование: освободившийся номер иначе «сел» бы в машину (или ушедший пассажир сел бы заново).
        if self
            .pending_shipment
            .is_some_and(|pending| pending.passenger == number || pending.carrier == number)
        {
            self.pending_shipment = None;
        }
        // `R4e`: скриптовое движение. Сохранённое значение лежит в акте ВНЕ сцены, но возвращает его сцена — здесь у неё отбирают это право.
        self.script_move_tickets.remove(&number);
        // `R4e`: кэш наведения; иначе подсказка над свежим трупом висела бы до первого движения мыши.
        self.cursor_pick_dirty = true;
        // `R6`: камера вида из глаз — раздел про `Camera::attached_body` в доке двери.
        if self.camera.attached_body() == Some(number) {
            let destination = self
                .person_camera_return
                .take()
                .unwrap_or_else(|| self.camera.pose());
            self.camera.detach_from_person(destination);
        }
        // `N2`: и ПАССАЖИРЫ. Поле «носитель» у оригинала — указатель (`sub_515EE0`), у порта номер, и здесь способы расходятся: слот носителя освободится, первый созданный получит тот же номер, и пассажир по номеру «сидел» бы уже в нём. Высадка возвращает им бит `0x10000` — обходам «на карте».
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

    /// `R3`: общий список сущностей — [`Self::entities`], только на чтение. `R8`: реестр живёт в держателе ВЕСЬ ЗАПУСК ([`super::entities`], ≙ ленивый статик `0x516550`), сцена держит его в аренду; через смену карты отряд переживает теми же записями и номерами.
    /// Номер слота — номер сущности и номер тела ([`Self::body`]). Отдаётся наружу, иначе проводку реестра нечем проверить: у него пока нет видимого на экране следствия.
    #[must_use]
    pub fn entities(&self) -> &registry::Registry<Body> {
        &self.entities
    }

    /// Исчерпан ли пул ОЗ тела? `false` у тела, здоровья которого порт не ведёт (машина, торговец): это ДРУГОЕ утверждение, чем «0 ОЗ» ([`PopulationPlacement::health`]), и счёт их мёртвыми вывел бы всю технику из игры.
    /// ⚠️ Каждый гейт «в игре ли ещё» спрашивает [`Self::is_gone`]. С `R4a2` они отвечают одно и то же (исчезнувшего тела больше не бывает) и остаются врозь, потому что спрашивают разное: здесь — смерть, там — «может ли тело ещё действовать».
    #[must_use]
    pub(in crate::level::scene) fn is_dead(&self, index: usize) -> bool {
        self.try_body(index)
            .and_then(|placement| placement.health)
            .is_some_and(|health| health.is_dead())
    }

    /// Тела по номеру НЕТ либо оно мертво. Единственный предикат всех проверок «в игре ли ещё»: выделение, стрельба (стрелок и цель), пополнение очков хода, ростер ИИ, занятость гекса, счёт тел на начале хода; раньше каждая решала сама, и большинство ошибалось.
    /// `R4a2`: «тела нет» отвечает ДА — прежнее поведение: исчезнувшее тело лежало помеченным и предикат отвечал «да» через пометку, теперь тела в слоте нет, а ответ обязан остаться; иначе гейт `if is_gone(n) { return; }` прошёл бы дальше и упал на [`Self::body`], паникующем по несуществующему номеру.
    /// ⚠️ Не путать с [`Self::is_dead`]: тот про смерть и по несуществующему номеру отвечает `false` нарочно — исчезновение убийством не является (`recon-script-09` §5).
    #[must_use]
    pub fn is_gone(&self, index: usize) -> bool {
        self.try_body(index).is_none() || self.is_dead(index)
    }

    /// Тело, которому `give(item)` без второго аргумента отдаёт предмет, — ПЕРВОЕ тело команды игрока в порядке обхода ≙ `sub_5C6B40()`, третий и последний из поисков цели `PoL::GiveItemsAct` («игрок»).
    /// ⚠️ Средний — текущий собеседник, `sub_6349C0()` — у порта аналога нет (тракт разговора не перенесён, [`super::super::logic::pol::act_world`]): пустой второй аргумент здесь значит игрока и только.
    pub(in crate::level::scene) fn player_body(&self) -> Option<usize> {
        self.experience_recipients().first().copied()
    }

    /// Тело с этим `sys_name` или `None` ≙ `sub_5C6A50(name)`, поиск в реестре, с которого начинается каждый сущностный глагол скрипта. Выбывшие тела пропускаются: реестр оригинала их не держит.
    /// ⚠️ `R4a1b`: первое — по возрастанию НОМЕРА, потому что [`Self::bodies`] обходит реестр (`[ДИЗ 0x513AF0]` — шаг это `+1` слот с пропуском пустых). На чистой загрузке это то же, что порядок расстановки, после `disappear` + `spawnz` — нет: освободившийся номер достаётся новому телу, и оно отвечает раньше соседей. Это шаг К оригиналу; расхождение записано в
    pub(in crate::level::scene) fn body_by_sys_name(&self, sys_name: &str) -> Option<usize> {
        self.bodies()
            .find(|&(index, placement)| placement.sys_name == sys_name && !self.is_gone(index))
            .map(|(index, _)| index)
    }

    /// Где тело стоит ПРЯМО СЕЙЧАС — оговорка [`ScriptWorld::entity_position`](crate::logic::pol::world::ScriptWorld::entity_position): идущее тело живёт на [`ActiveMovement::body`], а [`PopulationPlacement::position`] дописывается только по концу ходьбы.
    pub(in crate::level::scene) fn entity_world_position(&self, index: usize) -> Option<[f32; 3]> {
        if let Some(active) = self.active_movements.iter().find(|a| a.index == index) {
            return Some(active.body.position().to_array());
        }
        self.try_body(index).map(|placement| placement.position)
    }
}
