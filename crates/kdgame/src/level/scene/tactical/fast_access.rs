//! Тактика: кольцо быстрого доступа и предмет в руках.

use crate::level::scene::*;

impl GameScene {
    /// F5: собственная ветка клавиши `B` в `0x56A59D` `GameFormDetail::UsualInputManager::update` — три вызова в таком порядке [ДИЗ, `recon-keyboard-bindings.md` §3.1]:
    /// ```text
    /// call 0x538050   ; body -> its storage
    /// call 0x516c40   ; getter:  return *(storage + 72)
    /// neg / sbb / inc ; = (value == 0)
    /// call 0x51fc00   ; setter:  field = !value, then notification 0x1F
    /// ```
    /// ⛔ Ветка НЕ открывает экрана: ни один из `sub_47B760`, `sub_550850`, `sub_550960`, `sub_550AC0` (всё, чем оригинал открывает экраны) в ней не зовётся [ДИЗ]. Раньше порт открывал `InventoryScreen` и по `B`, и по кнопке HUD `13`; единственный вход — `I`.
    /// ⚠️ Что кнопка HUD `13` (`sub_56B780`) — ТА ЖЕ цепочка, слабее: §3.2 «Подтверждения из HUD [ВЫВ]», псевдокод Hex-Rays; порт подключает оба входа по этому чтению и говорит об этом, а не выдаёт за дизассемблированное.
    /// Оповещение `0x1F` заставляет `GameFormDetail::QuickSlotSelector` обновить панель; HUD порта пересобирается из [`Self::hud_state`] каждый кадр, поднимать нечего. Без выбора ничего не делает: `sub_538050` зовётся на ВЫБРАННОМ теле, другого хранилища нет.
    /// Поднятый флаг заодно САЖАЕТ курсор ([`Self::seat_fast_access_cursor`]): иначе откат `sub_516A10` на пустой курсор оставлял ствол в руках активным сразу после `B` («при выборе рюкзака кнопкой `B` всё равно виден пистолет в руках»).
    pub fn toggle_fast_access(&mut self) {
        let Some(index) = self.selected else {
            return;
        };
        let Some(placement) = self.try_body_mut(index) else {
            return;
        };
        placement.fast_access = !placement.fast_access;
        let on = placement.fast_access;
        eprintln!(
            "kdr level {}: body #{index} active item source = {} (storage+72, sub_56B780)",
            self.level_name,
            if on {
                "быстрый доступ"
            } else {
                "руки"
            }
        );
        if on {
            self.seat_fast_access_cursor(index);
        }
    }

    /// Первый шаг курсора быстрого доступа в момент подъёма флага ≙ конструктор `UsualFastAccessStrategy` `sub_57F180`. `sub_516A10` строит стратегию ЛЕНИВО, на первом вызове с поднятым флагом (`*(inv + 0x11C) = sub_580740(0, *(inv + 0x114))`, [ДИЗ `0x516A25`..`0x516A3E`]), и последнее действие конструктора — полный шаг курсора:
    /// ```text
    /// sub_57F180(this, owner):
    ///     *(this+2) = nullptr;                    // cursor empty
    ///     sub_514900(owner, observer, 27/28);     // inventory-change subscriptions
    ///     v5 = { ForwardIterator::vftable, 2047, ... };
    ///     sub_5830C0(v5);                         // <<< the step, IN THE CONSTRUCTOR
    ///     *(this+2) = v6;                         // cursor = the first accepted candidate
    /// ```
    /// ⚠️ [ВЫВ], не [ДИЗ]: тело — псевдокод Hex-Rays, дизассемблированы только адреса `0x57F180`/`0x5830C0` и вызов между ними.
    /// [ВЫВОД ПОРТА] УЖЕ посаженный курсор не трогается: стратегия оригинала строится один раз и переживает любое число нажатий `B` (`sub_51FC00` пишет `+72` и шлёт `0x1F`, объект `+0x11C` ничто не уничтожает — `UNRESOLVED-5`), повторный вход возвращает ТОТ ЖЕ предмет, а не первый.
    /// Объекта стратегии у порта нет: `fast_access_slot == None` (или указывающий мимо кольца, на опустевший слот) стоит за «стратегии ещё нет», и садится только это состояние.
    /// ⛔ Откат на руки НЕ убран: пустое кольцо оставляет курсор `None`, и [`Self::active_item_slot`] берёт `0x516A4F test eax,eax / je 0x516A81` как раньше — «рюкзак пуст, активно то, что в руках» (ветка дизассемблирована).
    pub(in crate::level::scene) fn seat_fast_access_cursor(&mut self, index: usize) {
        let Some(placement) = self.try_body(index) else {
            return;
        };
        let ring = Self::fast_access_ring(placement);
        if placement
            .fast_access_slot
            .is_some_and(|slot| ring.contains(&slot))
        {
            return;
        }
        // Прямой порядок — с того конца, откуда входит `sub_5830C0` (направление конструктора); ветка `next == true` [`Self::cycle_fast_access`] выбирает тот же элемент.
        let Some(first) = ring.first().copied() else {
            return;
        };
        self.body_mut(index).fast_access_slot = Some(first);
    }

    /// ≙ `sub_516A10` (`0x516A10`): «дай АКТИВНЫЙ предмет тела, **если его класс проходит `mask`**» — сведено к слоту, потому что слот — то, с чем работают все вызывающие порта. Функция целиком:
    /// ```text
    /// 0x516a1f  cmp  [esi+0x48], 1        ; the +72 flag `B` toggles
    /// 0x516a23  jne  0x516a81             ; != 1 -> the hands
    /// 0x516a44  call [eax+0xc]            ; FastAccessStrategy::current()
    /// 0x516a4f  test eax,eax / je 0x516a81; EMPTY CURSOR -> the hands as well
    /// 0x516a81  mov  eax,[esi+0x3c] / mov esi,[eax+0xc]   ; slots[3] = group 3, the hands
    /// 0x516a8b  call 0x5164e0 / call 0x4fb390             ; item -> ThingInfo -> class
    /// 0x516a99  test [ebp+8], eax / je 0x516aa5           ; class & MASK, else nullptr
    /// ```
    /// Опущенный [`PopulationPlacement::fast_access`] = слот `3` независимо от прочего, поднятый = [`PopulationPlacement::fast_access_slot`]; маска спрашивается у ОБОИХ, поэтому половина вызывающих оригинала пишет `sub_516A10(inv, 1)` — «активный предмет, если оружие». Одиннадцать битов и именованные маски — [`crate::logic::carried::class`].
    /// ⛔ Поднятый флаг НЕ значит «смотреть только в рюкзаке» [ДИЗ, `0x516A51 je 0x516A81`]: курсор в никуда откатывается на руки, как опущенный флаг (порт утверждал обратное и отвечал `None`).
    ///
    /// # Одно чтение порта (разведка молчит)
    ///
    /// Курсор над ПУСТЫМ слотом считается курсором в никуда — тот же откат на руки, что у нулевого `current()`, а не ползёт к ближайшему занятому: стратегия оригинала держит итератор в хранилище, и что она делает с опустевшим под ней слотом, не прослежено. [ВЫВОД ПОРТА]
    #[must_use]
    pub fn active_item_slot(&self, body: usize, mask: i32) -> Option<usize> {
        Self::active_item_slot_of(self.try_body(body)?, mask)
    }

    /// [`Self::active_item_slot`] для уже заимствованного тела.
    #[must_use]
    pub(in crate::level::scene) fn active_item_slot_of(
        placement: &PopulationPlacement,
        mask: i32,
    ) -> Option<usize> {
        let cursor = if placement.fast_access {
            placement
                .fast_access_slot
                .filter(|slot| placement.inventory.slot(*slot).is_some())
        } else {
            None
        };
        // `0x516A81`: руки — и ответ опущенного флага, И откат поднятого.
        let slot = match cursor {
            Some(slot) => slot,
            None => placement
                .inventory
                .iter_group(crate::logic::death::Group::Hands)
                .next()
                .map(|(slot, _item)| slot)?,
        };
        placement
            .inventory
            .slot(slot)
            .filter(|item| item.matches_class(mask))
            .map(|_item| slot)
    }

    /// ≙ ответ, которым `sub_548020` кормит ОБЕ свои половины: активный предмет (`sub_516A10(inv, 0x305)` — [`Self::active_item_slot_of`] с любой маской), прошедший шестиклассный фильтр рук ([`crate::logic::carried::fits_in_hands`], ≙ `sub_52D0E0`), разрешённый до [`crate::logic::hold::HeldItem`] — колонки матрицы видов И пропа `.SKIN` сразу.
    /// Колонка и модель не расходятся: у оригинала это один вызов (`sub_449850` = «Person::set weapon class + model name»). `None` — держимого активного предмета нет: обе половины `sub_548020` уходят в ветку пустых рук (маска `0x01` = [`hold::EMPTY_HANDS_CLASS`]).
    #[must_use]
    pub(in crate::level::scene) fn active_held_item(
        placement: &PopulationPlacement,
        tables: &ItemTables,
    ) -> Option<crate::logic::hold::HeldItem> {
        let slot = Self::active_item_slot_of(placement, carried::class::ANY)?;
        let item = placement.inventory.slot(slot)?;
        if !carried::fits_in_hands(item) {
            return None;
        }
        hold::resolve_as(tables, item.sys_name()?, item.table()?)
    }

    /// ≙ `sub_516A10(storage, 1)` для тела, несущего оружие как ПРЕДМЕТ: слот активного предмета, если это оружие, чью строку таблицы ещё несёт таблица, и патроны в нём. Это спрашивает каждый путь стрельбы — единственное место, где «активный предмет» и «магазин» согласованы: `EntityShootManager` (`sub_5AE2E0`) достаёт магазин ЧЕРЕЗ тот же предмет, которым стреляет
    /// (`0x5AE327 push 1` / `0x5AE332 call 0x516A10`), порт, взявший оружие из активного предмета, а магазин из рук, списывал бы ствол, из которого не стрелял.
    /// `None` у машины (её орудие — строка `tech.txt`, [`Self::body_weapon`]), у активного не-оружия и у оружия, чьего `sys_name` в таблице уже нет.
    #[must_use]
    pub(in crate::level::scene) fn active_weapon_slot_of(
        placement: &PopulationPlacement,
        tables: &ItemTables,
    ) -> Option<(usize, Option<i32>)> {
        let slot = Self::active_item_slot_of(placement, carried::class::WEAPON)?;
        let item = placement.inventory.slot(slot)?;
        item.weapon(tables)?;
        let rounds = match item {
            carried::Carried::Weapon { rounds, .. } => *rounds,
            _ => None,
        };
        Some((slot, rounds))
    }

    /// ≙ `sub_516A10(storage, 772)` — предмет, с которым уходит БРОСОК, слотом. `ThingThrowManager` (`sub_5AE600`) спрашивает активный предмет с маской броска, второй шаг `AttackCursorMgr` (`sub_571250`, клик `sub_568EB0`) считает цену броска тем же вызовом (`recon-active-item-consumers.md` §1.1/§1.2).
    /// `772` = `4 | 256 | 512` ([`carried::class::THROWN`]): граната, камера и щит — ОДНА ветка оригинала, разведка не смогла их разделить (`UNRESOLVED-4`), порт тоже.
    /// ⛔ Не `carried::grenade_slot`: тот читает слот `3` (руки), и весь путь броска спрашивал руки: граната под курсором быстрого доступа рисовалась на панели и не бросалась, а граната в руках бросалась, даже когда курсор стоял на стволе. Не-метательный активный предмет отвечает `None`, каждый вызывающий отказывает бросок — тот же ранний `nullptr`, что у выстрела на не-оружии.
    #[must_use]
    pub(in crate::level::scene) fn throw_item_slot_of(
        placement: &PopulationPlacement,
    ) -> Option<usize> {
        Self::active_item_slot_of(placement, carried::class::THROWN)
    }

    /// КОЛЬЦО, по которому ходит курсор быстрого доступа — занятые слоты, на которых `sub_5830C0`/`sub_582F50` реально останавливаются, по возрастанию слота. Три из четырёх условий шага курсора в порядке дизассемблера:
    ///
    /// | # | original | here |
    /// |---|---|---|
    /// | 1 | `sub_4FB390(...) & 2047` — маска класса | не фильтр: `2047` пропускает всё ([`crate::logic::carried::class`], одиннадцать битов) |
    /// | 3 | `sub_527F80(2, body, thing, 3, 0, 0)` → `sub_52D0E0(thing, 3)` | [`carried::fits_in_hands`] |
    /// | 4b | кандидат — НЕ предмет, лежащий СЕЙЧАС В РУКАХ | слот [`crate::logic::death::Group::Hands`] выброшен |
    ///
    /// # Почему руки выпадают, и почему выброс СЛОТА — то же самое
    ///
    /// ⛔ Не потому, что группа `8` их исключает: нет — `0x520636 cmp eax,8` / `0x52063B lea edx,[eax-7]` делают нижнюю границу `1`, слот `3` внутри диапазона [ДИЗ]; гипотеза «граница `4`» опровергнута этим байтом.
    /// Выбрасывает их ЧЕТВЁРТОЕ условие шага курсора: строит ВТОРОЙ итератор по группе `3` и отбрасывает кандидата, когда оба совпали [ДИЗ]:
    /// ```text
    /// 0x583195  push 3                  ; group 3 = the hands
    /// 0x58319d  call 0x520630
    /// 0x5831bd  je   0x583223           ; hands empty -> candidate ACCEPTED
    /// 0x5831cf  mov  eax, [edx+4]       ; id of the item in the hands
    /// 0x5831d2  cmp  eax, [ecx+4]       ; id of the candidate
    /// 0x5831d5  jne  0x583223           ; different -> ACCEPTED; equal -> skipped
    /// ```
    /// Шаг назад `sub_582F50` несёт тот же тест (`push 3` @ `0x583045`) [ДИЗ].
    /// ⚠️ Оригинал сравнивает ID ЭКЗЕМПЛЯРА (`item+4`), порт выбрасывает СЛОТ, и здесь это одно и то же (чтобы следующий читатель не счёл срезом): `item+4` — поле, которое сериализатор стратегии `sub_582BA0` пишет в сейв и по которому находит объект при загрузке, стабильный id экземпляра [ВЫВ, §2.2 разведки].
    /// У порта предмет живёт ровно в ОДНОМ слоте одного [`crate::logic::death::Inventory`] (`Inventory` владеет предметами, один экземпляр в двух слотах невозможен), поэтому «кандидат с id предмета в слоте 3» и «кандидат в слоте 3» называют один элемент кольца. Если предметы станут делимыми между слотами, вернуться к сравнению id.
    /// ⚠️ Два условия `sub_5830C0` НЕ воспроизведены (ОТСТУПЛЕНИЕ): проверка веса/совместимости `sub_52D0B0` и дедупликация `sub_583CD0`, сворачивающая два эквивалентных предмета в ОДНУ остановку кольца.
    /// [ВЫВОД ПОРТА] Порядок по возрастанию слота — конвенция порта ([`Self::cycle_fast_access`]).
    #[must_use]
    pub(in crate::level::scene) fn fast_access_ring(placement: &PopulationPlacement) -> Vec<usize> {
        let hands = crate::logic::death::Group::Hands.range(placement.inventory.slot_count());
        placement
            .inventory
            .iter_group(crate::logic::death::Group::Everything)
            .filter(|(slot, _item)| !hands.contains(slot))
            .filter(|(_slot, item)| carried::fits_in_hands(item))
            .map(|(slot, _item)| slot)
            .collect()
    }

    /// F5 ≙ `sub_56EFF0(hero, 0/1)` — курсор быстрого доступа на занятый слот дальше: то, что запускают `[`/`]` и две стрелки HUD. `next == true` = `sub_56EFF0(hero, 0)` ([`crate::level::hud::HudAction::NextItem`]) — клавиша `]` и `up_arrow` (`j = 1`); `false` = `sub_56EFF0(hero, 1)` — `[` и `down_arrow` (`j = 2`).
    /// Связь стрелка ↔ направление нелогична, и два прохода разведки расходятся ([`crate::level::hud::repeat_action`] несёт оба чтения).
    /// ⛔ Под [`PopulationPlacement::fast_access`]: для двух КЛАВИШ гейт дизассемблирован — `recon-keyboard-bindings.md` §2.2 [ДИЗ], «если режим быстрого доступа включён»; для двух ВИДЖЕТОВ — §3.2 [ВЫВ]: `sub_56DE20` запускает case `1` и `2` только при `sub_516C40(...) == 1`, `GameFormDetail::QuickSlotSelector` серит обе стрелки вне него (псевдокод Hex-Rays).
    /// Обход идёт по [`Self::fast_access_ring`] — занятые слоты группы `8` ([`crate::logic::death::Group::Everything`] — со слота `1`: рюкзак плюс всё надетое), которые можно держать в руках ([`crate::logic::carried::fits_in_hands`]) **и которые не сами руки** (жалоба владельца: «при выборе `B` рюкзака мы не должны видеть предметы в руках»; четвёртое условие шага курсора, дизассемблер — [`Self::fast_access_ring`]).
    /// Фильтр — тоже жалоба: цикл показывал БОЕПРИПАСЫ. Маска стратегии оригинала `2047` пропускает всё, патрон отвергает следующее условие того же шага `sub_5830C0` — `sub_527F80(2, body, thing, 3, 0, 0)`, первое действие которого `sub_52D0E0(thing, 3)`, шестиклассный whitelist группы 3: боеприпасы, импланты, броня, деньги и КЛЮЧИ вне кольца
    /// (ключ находит отдельный автоматический проход `sub_566F50`, которого у порта нет). ⚠️ Два условия `sub_5830C0` не воспроизведены (ОТСТУПЛЕНИЕ): вес/совместимость `sub_52D0B0` и дедупликация `sub_583CD0` (два предмета с ОДНИМ `Info` — одна остановка кольца).
    /// Три чтения порта там, где разведка молчит: [ВЫВОД ПОРТА] порядок — по возрастанию индекса слота (§3.2 говорит лишь «итерируется `sub_520630(storage, it, 8, 2047)`» под [ВЫВ], направление не задано; так ходит [`crate::logic::death::Inventory::iter_group`]);
    /// [ВЫВОД ПОРТА] курсор ЗАМЫКАЕТСЯ (упирается ли стратегия оригинала в концы или циклится — не в разведке; цикл выбран, потому что упор делал бы стрелки молча мёртвыми на концах, неотличимо от бага, ради которого F5);
    /// [ВЫВОД ПОРТА] курсор в никуда входит в кольцо с того конца, откуда пришло нажатие (ветка ниже). Возвращает, сдвинулся ли курсор, — для тестов.
    pub(in crate::level::scene) fn cycle_fast_access(&mut self, next: bool) -> bool {
        let Some(index) = self.selected else {
            return false;
        };
        let Some(placement) = self.try_body(index) else {
            return false;
        };
        if !placement.fast_access {
            return false;
        }
        let occupied = Self::fast_access_ring(placement);
        let Some(last) = occupied.len().checked_sub(1) else {
            // Не на что указывать: курсор остаётся, а не очищается.
            return false;
        };
        let position = placement
            .fast_access_slot
            .and_then(|cursor| occupied.iter().position(|slot| *slot == cursor));
        let target = match position {
            // [ВЫВОД ПОРТА] курсор в никуда (или на опустевший слот) входит в кольцо с того конца, откуда пришло нажатие.
            None => {
                if next {
                    occupied[0]
                } else {
                    occupied[last]
                }
            }
            Some(at) if next => occupied[(at + 1) % occupied.len()],
            Some(at) => occupied[(at + last) % occupied.len()],
        };
        self.body_mut(index).fast_access_slot = Some(target);
        // ⚠️ [ВЫВОД ПОРТА] Сообщение — добавка порта: `sub_56EFF0` ничего не постит, новый активный предмет оригинал показывает ПЕРЕРИСОВКОЙ `weapon_icon`/`ammo_desc` (`sub_466B30` из `WeaponSelector::visit`), что делает и панель порта ([`Self::hud_state`]); перерисовка — игровой канал, эта отладочная строка остаётся в STDERR ([`Self::tech_note`]).
        // Не врёт: выстрел (`Self::fire_between` → `GameScene::body_weapon`), перезарядка и цикл режима огня читают один ответ `sub_516A10`, названный предмет и есть тот, что использует спуск. Спрашивает `sub_516A10` ([`Self::active_item_slot`]) с маской «любой класс», а не перечитывает `target` — тот же ответ, что получает каждый потребитель.
        let name = self
            .active_item_slot(index, carried::class::ANY)
            .and_then(|slot| self.body(index).inventory.slot(slot))
            .map_or_else(|| "—".to_owned(), |item| self.item_label(item));
        self.tech_note(format!("активный предмет: {name}"));
        true
    }

    /// ≙ вся ветка пропа `sub_548020`, сведённая к числу: какой вид персонажа тело `index` должно рисовать в правой руке СЕЙЧАС.
    /// ```text
    /// 0x548089  test byte ptr [ebx+0x1c], 4   ; the "rebuild this part of the view" gate
    /// 0x548098  push 0x305                    ; mask 773
    /// 0x54809F  call 0x516a10                 ; <<< the ACTIVE ITEM, not slot 3
    /// 0x5480A6  je   0x5481eb                 ; no item -> the empty-hands arm
    /// 0x548105  call 0x449850                 ; Person::set weapon class + model name
    /// ```
    /// [ДИЗ], `recon-fastaccess-hands.md` §4. Слот `3` в `sub_548020` не читается вовсе — руки появляются только как откат `sub_516A10`: потому проп и иконка панели у оригинала разойтись не могут, а у порта расходились.
    /// ⛔ Маска `0x305`, не [`carried::class::ANY`], и порт не притворяется, что знает её биты: `773 = 772 | 1` — маска броска плюс бит оружия, значения битов разведка помечает неразрешёнными (`UNRESOLVED-3`). Вместо этого спрашивается [`Self::active_item_slot`] с `ANY` и фильтруется [`crate::logic::carried::fits_in_hands`] — шесть рукодержимых классов `sub_52D0E0`.
    /// На модели предметов порта ответы совпадают: любой класс `773` рукодержим, а любой не-названный отвергает фильтр; если бит `773` расшифруют уже, учить надо эту строку. [ВЫВОД ПОРТА]
    /// Имя модели — от ПРЕДМЕТА, разрешается здесь и сейчас ([`crate::logic::hold::resolve_as`], тот же вызов, что у загрузки), таблица читается только на шаге имя→вид ([`Self::prop_kinds`]) — это и есть дефект «оружие не рисуется в руке после перекладывания» (раньше слот искался в карте тела, построенной при загрузке, и переложенный предмет из неё выпадал).
    /// КЛАСС той же `sub_548020` едет по тому же покадровому диффу: [`Self::take_held_kind_changes`] переспрашивает [`Self::active_held_item`] (ответ, который разрешает этот метод), [`Self::reread_weapon_class`] переразрешает пулы при смене колонки — колонка и модель не расходятся, как у оригинала (один вызов `sub_516A10`, `sub_449850` ставит оба).
    #[must_use]
    pub(in crate::level::scene) fn active_prop_kind(&self, index: usize) -> Option<usize> {
        let placement = self.try_body(index)?;
        let slot = Self::active_item_slot_of(placement, carried::class::ANY)?;
        let item = placement.inventory.slot(slot)?;
        self.prop_kind_of(item)
    }

    /// Поиск [`Self::prop_kinds`] для ОДНОГО носимого предмета: `hold_model` → рисуемый вид. Выделен из [`Self::active_prop_kind`], потому что путь загрузки разрешает те же два шага ([`crate::logic::hold::resolve_as`], затем `.SKIN`), и их удобно сравнивать.
    /// `resolve_as`, не `resolve`: ТАБЛИЦА известна из варианта [`carried::Carried`], ничего не угадывается (`hold::resolve` ошибается на `fiery_grenade`).
    #[must_use]
    pub(in crate::level::scene) fn prop_kind_of(&self, item: &carried::Carried) -> Option<usize> {
        if !carried::fits_in_hands(item) {
            return None;
        }
        let resolved = hold::resolve_as(&self.item_tables, item.sys_name()?, item.table()?)?;
        let skin_logical = resolved.skin_logical?;
        self.prop_kinds.get(&skin_logical.to_lowercase()).copied()
    }

    /// Тела, чей проп расходится с тем, что рендеру сказали в прошлый раз, с видом, который они должны держать, — запись обновляется, следующий кадр ничего не пушит. ДИФФ, а не покадровый пин: смена пропа перераспределяет per-piece staging-буферы на стороне GPU (`crate::level::skin_pass::SkinPass::set_held_kind`), пуш каждого тела каждый кадр пересобирал бы вершинные буферы каждого вооружённого тела шестьдесят раз в секунду.
    /// ⚠️ Индекс — индекс [`PopulationPlacement`] как индекс ПЕРСОНАЖА, как у остальных оверрайдов файла (`GpuLevel::set_character_transform_override`: два делят индекс).
    pub(in crate::level::scene) fn take_held_kind_changes(
        &mut self,
    ) -> Vec<(usize, Option<usize>)> {
        let mut changes = Vec::new();
        // `R4a1`: обход по РЕЕСТРУ, номера снимаются заранее — тело ниже правится, обход открытым держать нельзя.
        let numbers: Vec<usize> = self.body_numbers().collect();
        for index in numbers {
            // Тот же кадровый дифф переспрашивает и КЛАСС — вторую половину `sub_548020` (врата `0x548089` перезапускают ОДИН запрос `sub_516A10`, `sub_449850` ставит класс И модель одним вызовом). Перекладывание предмета меняет инвентарь в десятке мест; вместо звонка из каждого писателя класс перечитывается здесь, у дифф-обхода, который и так идёт по всем телам каждый кадр.
            // [ВЫВОД ПОРТА] «когда именно» — у движка тот же ответ: при следующей перестройке вида.
            let wanted_class = self
                .try_body(index)
                .filter(|placement| placement.weapon_class.is_some())
                .map(|placement| {
                    Self::active_held_item(placement, &self.item_tables)
                        .and_then(|item| item.class)
                        .unwrap_or(hold::EMPTY_HANDS_CLASS)
                });
            if wanted_class.is_some_and(|class| {
                self.try_body(index)
                    .is_some_and(|placement| placement.weapon_class != Some(class))
            }) {
                self.reread_weapon_class(index);
            }
            let wanted = self.active_prop_kind(index);
            let Some(placement) = self.try_body_mut(index) else {
                continue;
            };
            if placement.drawn_prop_kind == wanted {
                continue;
            }
            placement.drawn_prop_kind = wanted;
            changes.push((index, wanted));
        }
        changes
    }

    /// ≙ класс-плечо `sub_548020`, перезапущенное ПОСЛЕ смены инвентаря: врата `0x548089` (`test byte [ebx+0x1c], 4`) ведут к одному запросу `sub_516A10(inv, 0x305)`, `sub_449850` ставит класс И модель. Проп подхватывает кадровый дифф ([`Self::take_held_kind_changes`]), здесь — колонка: пулы трёх блоков стоек, вето бега и цена гекса, тем же порядком шагов, что [`Self::set_stance`].
    /// Тело без колонки (`weapon_class == None`: техника, неразрешённые кожа/виды) класса не имеет и не меняет. Неразрешившиеся пулы нового класса оставляют СТАРЫЙ (диагностика в stderr): пустой результат `resolve_idle_pools` — деградация данных, а не смена класса.
    pub(in crate::level::scene) fn reread_weapon_class(&mut self, index: usize) {
        let Some(placement) = self.try_body(index) else {
            return;
        };
        if placement.weapon_class.is_none() {
            return;
        }
        let class = Self::active_held_item(placement, &self.item_tables)
            .and_then(|item| item.class)
            .unwrap_or(hold::EMPTY_HANDS_CLASS);
        if placement.weapon_class == Some(class) {
            return;
        }
        let species_path = placement.animations.clone();
        let assets = Rc::clone(&self.assets);
        let mut diagnostics = BTreeSet::new();
        let Some(pools) = resolve_idle_pools(
            &assets,
            &species_path,
            class,
            &mut self.clip_caches,
            &mut diagnostics,
        ) else {
            for diagnostic in diagnostics {
                eprintln!("kdr level {}: {diagnostic}", self.level_name);
            }
            eprintln!(
                "kdr level {}: body #{index}: class {class:?} resolves no clip pools; the old \
                 column stays",
                self.level_name
            );
            return;
        };
        for diagnostic in diagnostics {
            eprintln!("kdr level {}: {diagnostic}", self.level_name);
        }
        let unit_inv = self.unit_inv;
        let Some(placement) = self.try_body_mut(index) else {
            return;
        };
        placement.weapon_class = Some(class);
        placement.run_clips_by_stance = [pools.stand.run.len(), pools.crouch.run.len()];
        // `sub_514A70` для текущей стойки (шаг 3 `set_stance`), затем `sub_545F70`: телу, чей новый класс не тянет бег, бег гасится подстановкой шага, как после любой смены экипировки.
        placement.can_run = placement.can_run_in(placement.stance);
        placement.gait =
            movepoints::set_gait(placement.gait, placement.gait, placement.can_run).gait;
        let (stance, gait) = (placement.stance, placement.gait);
        if let (Some(unit_inv), Some(movement)) = (unit_inv, placement.movement.as_mut()) {
            // `sub_583730`, та же формула, что перезапускают `set_gait`/`set_stance`.
            movement.mp_per_hex =
                movepoints::mp_per_hex(movement.dexterity, stance, gait, &unit_inv);
        }
        if let Some(body) = self.entities.payload_mut(index) {
            body.stance_pools = Some(pools.clone());
            // Рендеру — блок ТОЙ стойки, в которой тело стоит (тот же пуш, что у `set_stance`).
            self.pending_stance_pools
                .push((index, pools.for_stance(stance).clone()));
        }
        // Подсветка хода — `MP / mp_per_hex`, а цена только что сменилась (`set_gait`/`set_stance` гасят её той же парой).
        self.invalidate_move_range();
    }
}
