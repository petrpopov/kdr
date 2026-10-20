//! Тактика: кольцо быстрого доступа и предмет в руках.

use crate::level::scene::*;
use crate::logic::placement::PopulationPlacement;

impl GameScene {
    /// F5: собственная ветка клавиши `B` в `0x56A59D` `GameFormDetail::UsualInputManager::update` —
    /// три вызова по порядку {ДИЗ}:
    /// ```text
    /// call 0x538050   ; body -> its storage
    /// call 0x516c40   ; getter:  return *(storage + 72)
    /// neg / sbb / inc ; = (value == 0)
    /// call 0x51fc00   ; setter:  field = !value, then notification 0x1F
    /// ```
    /// ⛔ Ветка НЕ открывает экран: ни один из `sub_47B760`, `sub_550850`, `sub_550960`,
    /// `sub_550AC0` (чем оригинал открывает экраны) в ней не зовётся {ДИЗ}; единственный вход в
    /// `InventoryScreen` — `I` (раньше `B` и кнопка HUD `13` открывали). ⚠️ Что кнопка HUD `13`
    /// (`sub_56B780`) — ТА ЖЕ цепочка, слабее: псевдокод Hex-Rays {ВЫВ}; порт подключает оба входа
    /// по этому чтению. Оповещение `0x1F` обновляет `GameFormDetail::QuickSlotSelector`, HUD порта
    /// пересобирается каждый кадр; без выбора ничего (`sub_538050` — на ВЫБРАННОМ теле). Поднятый
    /// флаг САЖАЕТ курсор (`Self::seat_fast_access_cursor`): иначе откат `sub_516A10` на пустой
    /// курсор оставлял ствол в руках активным после `B`.
    pub fn toggle_fast_access(&mut self) {
        let Some(index) = self.world.selected else {
            return;
        };
        let Some(placement) = self.try_body_mut(index) else {
            return;
        };
        placement.fast_access = !placement.fast_access;
        let on = placement.fast_access;
        eprintln!(
            "kdrport level {}: body #{index} active item source = {} (storage+72, sub_56B780)",
            self.level.name,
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

    /// Первый шаг курсора быстрого доступа в момент подъёма флага ≙ конструктор
    /// `UsualFastAccessStrategy` `sub_57F180`: `sub_516A10` строит стратегию ЛЕНИВО на первом
    /// вызове с поднятым флагом (`*(inv + 0x11C) = sub_580740(0, *(inv + 0x114))`, {ДИЗ
    /// `0x516A25`..`0x516A3E`}), и конструктор делает полный шаг курсора:
    /// ```text
    /// sub_57F180(this, owner):
    ///     *(this+2) = nullptr;                    // cursor empty
    ///     sub_514900(owner, observer, 27/28);     // inventory-change subscriptions
    ///     v5 = { ForwardIterator::vftable, 2047, ... };
    ///     sub_5830C0(v5);                         // <<< the step, IN THE CONSTRUCTOR
    ///     *(this+2) = v6;                         // cursor = the first accepted candidate
    /// ```
    /// ⚠️ {ВЫВ}, не {ДИЗ}: тело — псевдокод Hex-Rays, дизассемблированы адреса
    /// `0x57F180`/`0x5830C0` и вызов между ними. {ВЫВОД ПОРТА} УЖЕ посаженный курсор не трогается:
    /// стратегия строится один раз и переживает любое число `B` (`sub_51FC00` пишет `+72` и шлёт
    /// `0x1F`, объект `+0x11C` не уничтожается — `UNRESOLVED-5`), повторный вход возвращает ТОТ ЖЕ
    /// предмет. Объекта стратегии у порта нет: `fast_access_slot == None` (или мимо кольца) =
    /// «стратегии ещё нет», садится только это. ⛔ Откат на руки НЕ убран: пустое кольцо оставляет
    /// курсор `None`, [`Self::active_item_slot`] берёт `0x516A4F test eax,eax / je 0x516A81` —
    /// «рюкзак пуст, активно то, что в руках».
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

    /// ≙ `sub_516A10` (`0x516A10`): «дай АКТИВНЫЙ предмет тела, **если его класс проходит `mask`**»
    /// — сведено к слоту (с ним работают вызывающие порта). Целиком:
    /// ```text
    /// 0x516a1f  cmp  [esi+0x48], 1        ; the +72 flag `B` toggles
    /// 0x516a23  jne  0x516a81             ; != 1 -> the hands
    /// 0x516a44  call [eax+0xc]            ; FastAccessStrategy::current()
    /// 0x516a4f  test eax,eax / je 0x516a81; EMPTY CURSOR -> the hands as well
    /// 0x516a81  mov  eax,[esi+0x3c] / mov esi,[eax+0xc]   ; slots[3] = group 3, the hands
    /// 0x516a8b  call 0x5164e0 / call 0x4fb390             ; item -> ThingInfo -> class
    /// 0x516a99  test [ebp+8], eax / je 0x516aa5           ; class & MASK, else nullptr
    /// ```
    /// Опущенный [`PopulationPlacement::fast_access`] = слот `3`, поднятый =
    /// [`PopulationPlacement::fast_access_slot`]; маска спрашивается у ОБОИХ, поэтому половина
    /// вызывающих оригинала пишет `sub_516A10(inv, 1)` («если оружие»); одиннадцать битов и маски —
    /// [`crate::logic::carried::class`]. ⛔ Поднятый флаг НЕ значит «только рюкзак» [ДИЗ, `0x516A51
    /// je 0x516A81`]: курсор в никуда откатывается на руки (порт отвечал `None`). Одно чтение порта
    /// (разведка молчит): курсор над ПУСТЫМ слотом = курсор в никуда (откат на руки), а не к
    /// ближайшему занятому; что делает стратегия с опустевшим слотом, не прослежено. {ВЫВОД ПОРТА}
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

    /// КОЛЬЦО курсора быстрого доступа — занятые слоты, на которых `sub_5830C0`/`sub_582F50`
    /// останавливаются, по возрастанию слота. Три из четырёх условий шага (порядок дизассемблера):
    ///
    /// | # | original | here |
    /// |---|---|---|
    /// | 1 | `sub_4FB390(...) & 2047` — маска класса | не фильтр: `2047` пропускает всё ([`crate::logic::carried::class`], одиннадцать битов) |
    /// | 3 | `sub_527F80(2, body, thing, 3, 0, 0)` → `sub_52D0E0(thing, 3)` | [`carried::fits_in_hands`] |
    /// | 4b | кандидат — НЕ предмет, лежащий СЕЙЧАС В РУКАХ | слот [`crate::logic::death::Group::Hands`] выброшен |
    ///
    /// ⛔ Руки выпадают не из-за группы `8`: `0x520636 cmp eax,8` / `0x52063B lea edx,[eax-7]` дают
    /// нижнюю границу `1`, слот `3` внутри {ДИЗ} (гипотеза «граница `4`» опровергнута). Их
    /// выбрасывает ЧЕТВЁРТОЕ условие: ВТОРОЙ итератор по группе `3`, кандидат отбрасывается при
    /// совпадении {ДИЗ}:
    /// ```text
    /// 0x583195  push 3                  ; group 3 = the hands
    /// 0x58319d  call 0x520630
    /// 0x5831bd  je   0x583223           ; hands empty -> candidate ACCEPTED
    /// 0x5831cf  mov  eax, [edx+4]       ; id of the item in the hands
    /// 0x5831d2  cmp  eax, [ecx+4]       ; id of the candidate
    /// 0x5831d5  jne  0x583223           ; different -> ACCEPTED; equal -> skipped
    /// ```
    /// Шаг назад `sub_582F50` несёт тот же тест (`push 3` @ `0x583045`) {ДИЗ}. ⚠️ Оригинал
    /// сравнивает ID ЭКЗЕМПЛЯРА (`item+4`; его пишет сериализатор `sub_582BA0` в сейв и по нему
    /// находит объект — стабильный id {ВЫВ}), порт выбрасывает СЛОТ — это одно и то же: предмет
    /// живёт в ОДНОМ слоте одного [`crate::logic::death::Inventory`]; если предметы станут делимыми
    /// между слотами, вернуться к сравнению id. ⚠️ ОТСТУПЛЕНИЕ: два условия `sub_5830C0` не
    /// воспроизведены — проверка веса/совместимости `sub_52D0B0` и дедупликация `sub_583CD0` (два
    /// эквивалентных предмета — ОДНА остановка). {ВЫВОД ПОРТА} Порядок по возрастанию слота —
    /// конвенция ([`Self::cycle_fast_access`]).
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

    /// ≙ `UsualFastAccessStrategy::onEntityEvent` код 28 → `sub_581BB0` {ПСК}: из хранилища ушёл предмет, на котором стоял курсор быстрого доступа (бросок гранаты, выброс). Цикл `0x581BEA`: пока кандидат НЕ равен ушедшему (`sub_536350` ни в одну сторону), запоминается первый кандидат и идём дальше; нашёлся РАВНЫЙ — курсор на него (две гранаты: бросили одну — курсор остаётся на второй); равных нет — курсор на ПЕРВЫЙ предмет кольца (следующий предмет рюкзака); кольцо пусто — курсор в никуда и флаг `+72` сбрасывается (`sub_51FC00(storage, 0)`: источник активного предмета — снова руки).
    /// «Равный» — один `sys_name` и одна таблица ({ВЫВОД ПОРТА}: `sub_536350` сверяет класс, имя и для оружия/патронов состояние; рюкзачные кольцевые предметы порта различаются именем).
    pub(in crate::level::scene) fn reseat_fast_access_after_removal(
        &mut self,
        index: usize,
        removed: &carried::Carried,
    ) {
        let Some(placement) = self.try_body(index) else {
            return;
        };
        if !placement.fast_access {
            return;
        }
        let ring = Self::fast_access_ring(placement);
        let same = |slot: usize| {
            placement.inventory.slot(slot).is_some_and(|item| {
                item.sys_name() == removed.sys_name() && item.table() == removed.table()
            })
        };
        let target = ring
            .iter()
            .copied()
            .find(|slot| same(*slot))
            .or_else(|| ring.first().copied());
        let body = self.body_mut(index);
        body.fast_access_slot = target;
        if target.is_none() {
            body.fast_access = false;
        }
        body.fast_access_item = target.and_then(|slot| body.inventory.slot(slot).cloned());
        let gone = self.item_label(removed);
        let now = Self::active_item_slot_of(self.body(index), carried::class::ANY)
            .and_then(|slot| self.body(index).inventory.slot(slot))
            .map_or_else(|| "—".to_owned(), |item| self.item_label(item));
        self.tech_note(format!(
            "body #{index}: «{gone}» ушёл из-под курсора быстрого доступа -- активный предмет: {now} (sub_581BB0: равный, иначе первый предмет кольца)"
        ));
    }

    /// Раз в кадр: строка лога при смене активного предмета ВЫБРАННОГО тела (≙ `sub_516A10(storage, 0x7FF)` — то, что рисует иконка панели и что берут выстрел и бросок). Ловит любую смену: курсор, `B`, расход гранаты ([`Self::reseat_fast_access_after_removal`]), перекладку. Только stderr — оригинал ничего не постит.
    pub(in crate::level::scene) fn note_active_item_change(&mut self) {
        let Some(index) = self.world.selected else {
            self.world.active_item_seen = None;
            return;
        };
        let Some(placement) = self.try_body(index) else {
            return;
        };
        let source = if placement.fast_access {
            "быстрый доступ"
        } else {
            "руки"
        };
        let label = Self::active_item_slot_of(placement, carried::class::ANY)
            .and_then(|slot| placement.inventory.slot(slot).map(|item| (slot, item)))
            .map_or_else(
                || format!("— ({source})"),
                |(slot, item)| format!("{} (слот {slot}, {source})", self.item_label(item)),
            );
        if self.world.active_item_seen.as_ref() == Some(&(index, label.clone())) {
            return;
        }
        let first = self
            .world
            .active_item_seen
            .as_ref()
            .is_none_or(|(seen, _)| *seen != index);
        self.world.active_item_seen = Some((index, label.clone()));
        if !first {
            self.tech_note(format!("body #{index} активный предмет: {label}"));
        }
    }

    /// Раз в кадр: курсор быстрого доступа, чей слот опустел по любой причине, переезжает так же, как при событии 28 ([`Self::reseat_fast_access_after_removal`]); занятый слот запоминает предмет под курсором для следующего раза. Оригинал реагирует на событие хранилища, у порта событий нет.
    pub(in crate::level::scene) fn settle_fast_access_cursors(&mut self) {
        let numbers: Vec<usize> = self.bodies().map(|(index, _)| index).collect();
        for index in numbers {
            let Some(placement) = self.try_body(index) else {
                continue;
            };
            if !placement.fast_access {
                continue;
            }
            let Some(slot) = placement.fast_access_slot else {
                continue;
            };
            match placement.inventory.slot(slot).cloned() {
                Some(item) => {
                    if placement.fast_access_item.as_ref() != Some(&item) {
                        self.body_mut(index).fast_access_item = Some(item);
                    }
                }
                None => {
                    if let Some(removed) = placement.fast_access_item.clone() {
                        self.reseat_fast_access_after_removal(index, &removed);
                    }
                }
            }
        }
        self.note_active_item_change();
    }

    /// F5 ≙ `sub_56EFF0(hero, 0/1)` — курсор быстрого доступа на занятый слот дальше (`[`/`]` и
    /// стрелки HUD): `next == true` = `sub_56EFF0(hero, 0)`
    /// ([`crate::level::hud::HudAction::NextItem`]) — `]` и `up_arrow` (`j = 1`); `false` =
    /// `sub_56EFF0(hero, 1)` — `[` и `down_arrow` (`j = 2`). Связь стрелка ↔ направление нелогична,
    /// два прохода разведки расходятся ([`crate::level::hud::repeat_action`] несёт оба). ⛔ Под
    /// [`PopulationPlacement::fast_access`]: для КЛАВИШ гейт дизассемблирован ({ДИЗ} «если режим
    /// включён»), для ВИДЖЕТОВ — {ВЫВ}: `sub_56DE20` запускает case `1`/`2` при `sub_516C40(...) ==
    /// 1`, `QuickSlotSelector` серит стрелки вне него. Обход — [`Self::fast_access_ring`]: слоты
    /// группы `8` ([`crate::logic::death::Group::Everything`], со слота `1`), годные в руки
    /// ([`crate::logic::carried::fits_in_hands`]) **и не сами руки** (жалоба владельца: «при выборе
    /// `B` рюкзака мы не должны видеть предметы в руках»). Фильтр — тоже жалоба (цикл показывал
    /// БОЕПРИПАСЫ): маска `2047` пропускает всё, патрон отвергает следующее условие шага
    /// `sub_5830C0` — `sub_527F80(2, body, thing, 3, 0, 0)` → `sub_52D0E0(thing, 3)`, whitelist из
    /// шести классов: боеприпасы, импланты, броня, деньги и КЛЮЧИ вне кольца (ключ находит
    /// автопроход `sub_566F50`, его у порта нет). ⚠️ ОТСТУПЛЕНИЕ: два условия `sub_5830C0` не
    /// воспроизведены — `sub_52D0B0` (вес/совместимость) и `sub_583CD0` (дедупликация). Три чтения
    /// порта (разведка молчит): {ВЫВОД ПОРТА} порядок по возрастанию слота (§3.2: «итерируется
    /// `sub_520630(storage, it, 8, 2047)`» под {ВЫВ}, направление не задано; так ходит
    /// [`crate::logic::death::Inventory::iter_group`]); {ВЫВОД ПОРТА} курсор ЗАМЫКАЕТСЯ (упор делал
    /// бы стрелки неотличимо мёртвыми на концах); {ВЫВОД ПОРТА} курсор в никуда входит в кольцо с
    /// того конца, откуда нажатие. Возвращает, сдвинулся ли курсор (для тестов).
    pub(in crate::level::scene) fn cycle_fast_access(&mut self, next: bool) -> bool {
        let Some(index) = self.world.selected else {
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
            // {ВЫВОД ПОРТА} курсор в никуда (или на опустевший слот) входит в кольцо с того конца, откуда пришло нажатие.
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
        // ⚠️ {ВЫВОД ПОРТА} Сообщение — добавка порта: `sub_56EFF0` ничего не постит, новый активный предмет оригинал показывает ПЕРЕРИСОВКОЙ `weapon_icon`/`ammo_desc` (`sub_466B30` из `WeaponSelector::visit`), что делает и панель порта ([`Self::hud_state`]); перерисовка — игровой канал, эта отладочная строка остаётся в STDERR ([`Self::tech_note`]).
        // Не врёт: выстрел (`Self::fire_between` → `GameScene::body_weapon`), перезарядка и цикл режима огня читают один ответ `sub_516A10`, названный предмет и есть тот, что использует спуск. Спрашивает `sub_516A10` ([`Self::active_item_slot`]) с маской «любой класс», а не перечитывает `target` — тот же ответ, что получает каждый потребитель.
        let name = self
            .active_item_slot(index, carried::class::ANY)
            .and_then(|slot| self.body(index).inventory.slot(slot))
            .map_or_else(|| "—".to_owned(), |item| self.item_label(item));
        self.tech_note(format!("активный предмет: {name}"));
        true
    }

    /// ≙ ветка пропа `sub_548020`, сведённая к числу: какой вид персонажа тело `index` рисует в
    /// правой руке СЕЙЧАС {ДИЗ}:
    /// ```text
    /// 0x548089  test byte ptr [ebx+0x1c], 4   ; the "rebuild this part of the view" gate
    /// 0x548098  push 0x305                    ; mask 773
    /// 0x54809F  call 0x516a10                 ; <<< the ACTIVE ITEM, not slot 3
    /// 0x5480A6  je   0x5481eb                 ; no item -> the empty-hands arm
    /// 0x548105  call 0x449850                 ; Person::set weapon class + model name
    /// ```
    /// Слот `3` в `sub_548020` не читается — руки только как откат `sub_516A10`: потому проп и
    /// иконка панели у оригинала не расходятся (у порта расходились). ⛔ Маска `0x305`, не
    /// [`carried::class::ANY`]: `773 = 772 | 1` (маска броска + бит оружия), биты разведка помечает
    /// неразрешёнными (`UNRESOLVED-3`); порт спрашивает [`Self::active_item_slot`] с `ANY` и
    /// фильтрует [`crate::logic::carried::fits_in_hands`] (шесть рукодержимых классов
    /// `sub_52D0E0`); на модели порта ответы совпадают, расшифруют бит — учить эту строку {ВЫВОД
    /// ПОРТА}. Имя модели — от ПРЕДМЕТА, разрешается сейчас ([`crate::logic::hold::resolve_as`]),
    /// таблица — только на шаге имя→вид ([`LevelData::prop_kinds`]): иначе «оружие не рисуется после
    /// перекладывания». КЛАСС той же `sub_548020` едет тем же покадровым диффом
    /// ([`Self::take_held_kind_changes`], [`Self::active_held_item`],
    /// [`Self::reread_weapon_class`]): колонка и модель не расходятся (один `sub_516A10`,
    /// `sub_449850` ставит оба).
    #[must_use]
    pub(in crate::level::scene) fn active_prop_kind(&self, index: usize) -> Option<usize> {
        let placement = self.try_body(index)?;
        let slot = Self::active_item_slot_of(placement, carried::class::ANY)?;
        let item = placement.inventory.slot(slot)?;
        self.prop_kind_of(item)
    }

    /// Поиск [`LevelData::prop_kinds`] для ОДНОГО носимого предмета: `hold_model` → рисуемый вид. Выделен из [`Self::active_prop_kind`], потому что путь загрузки разрешает те же два шага ([`crate::logic::hold::resolve_as`], затем `.SKIN`), и их удобно сравнивать.
    /// `resolve_as`, не `resolve`: ТАБЛИЦА известна из варианта [`carried::Carried`], ничего не угадывается (`hold::resolve` ошибается на `fiery_grenade`).
    #[must_use]
    pub(in crate::level::scene) fn prop_kind_of(&self, item: &carried::Carried) -> Option<usize> {
        if !carried::fits_in_hands(item) {
            return None;
        }
        let resolved = hold::resolve_as(&self.level.item_tables, item.sys_name()?, item.table()?)?;
        let skin_logical = resolved.skin_logical?;
        self.level
            .prop_kinds
            .get(&skin_logical.to_lowercase())
            .copied()
    }

    /// Тела, чей проп расходится с тем, что рендеру сказали в прошлый раз, с видом, который они должны держать, — запись обновляется, следующий кадр ничего не пушит. ДИФФ, а не покадровый пин: смена пропа перераспределяет per-piece staging-буферы на стороне GPU (`crate::level::skin_pass::SkinPass::set_held_kind`), пуш каждого тела каждый кадр пересобирал бы вершинные буферы каждого вооружённого тела шестьдесят раз в секунду.
    /// ⚠️ Индекс — индекс [`PopulationPlacement`] как индекс ПЕРСОНАЖА, как у остальных оверрайдов файла (`GpuLevel::set_character_transform_override`: два делят индекс).
    pub(in crate::level::scene) fn take_held_kind_changes(
        &mut self,
    ) -> Vec<(usize, Option<usize>)> {
        // До диффа: курсор, чей предмет ушёл, должен сесть на преемника раньше, чем вид спросит активный предмет.
        self.settle_fast_access_cursors();
        let mut changes = Vec::new();
        // Обход по РЕЕСТРУ, номера снимаются заранее — тело ниже правится, обход открытым держать нельзя.
        let numbers: Vec<usize> = self.body_numbers().collect();
        for index in numbers {
            // Тот же кадровый дифф переспрашивает и КЛАСС — вторую половину `sub_548020` (врата `0x548089` перезапускают ОДИН запрос `sub_516A10`, `sub_449850` ставит класс И модель одним вызовом). Перекладывание предмета меняет инвентарь в десятке мест; вместо звонка из каждого писателя класс перечитывается здесь, у дифф-обхода, который и так идёт по всем телам каждый кадр.
            // {ВЫВОД ПОРТА} «когда именно» — у движка тот же ответ: при следующей перестройке вида.
            let wanted_class = self
                .try_body(index)
                .filter(|placement| placement.weapon_class.is_some())
                .map(|placement| {
                    Self::active_held_item(placement, &self.level.item_tables)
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
        let class = Self::active_held_item(placement, &self.level.item_tables)
            .and_then(|item| item.class)
            .unwrap_or(hold::EMPTY_HANDS_CLASS);
        if placement.weapon_class == Some(class) {
            return;
        }
        let species_path = placement.animations.clone();
        let assets = Rc::clone(&self.level.assets);
        let mut diagnostics = BTreeSet::new();
        let Some(pools) = resolve_idle_pools(
            &assets,
            &species_path,
            class,
            &mut self.level.clip_caches,
            &mut diagnostics,
        ) else {
            for diagnostic in diagnostics {
                eprintln!("kdrport level {}: {diagnostic}", self.level.name);
            }
            eprintln!(
                "kdrport level {}: body #{index}: class {class:?} resolves no clip pools; the old \
                 column stays",
                self.level.name
            );
            return;
        };
        for diagnostic in diagnostics {
            eprintln!("kdrport level {}: {diagnostic}", self.level.name);
        }
        let unit_inv = self.level.unit_inv;
        let anispeed = self.world.anispeed;
        let Some(placement) = self.try_body_mut(index) else {
            return;
        };
        placement.weapon_class = Some(class);
        // {ДИЗ sub_44E1C0} скорость ходьбы оригинал мерит у КЛИПА, который тело играет в момент начала ходьбы (`sub_448B40` ставит клип, затем корень сэмплируется на `rec[0]` и `rec[+20]`), а не раз при загрузке: клипы нового класса (`Rifle`, `Freehands`…) несут другое смещение корня (`p_st_walk` 2.70, `rf_st_walk` 2.24, `f_st_civwalk` 1.42 u/s при 1.5), и скорость прежнего класса при ногах нового даёт скольжение. Замер как при загрузке (`record_gait_speeds`): первый клип пула, в Walk/Run клеток с несколькими клипами в данных нет.
        let measure = |pool: &std::sync::Arc<[std::sync::Arc<crate::model::pose::Clip>]>| {
            pool.first()
                .map(|clip| crate::logic::movement::walking_speed(clip, anispeed))
        };
        placement.walk_speed = measure(&pools.stand.walk);
        placement.run_speed = measure(&pools.stand.run);
        placement.crouch_walk_speed = measure(&pools.crouch.walk);
        placement.crouch_run_speed = measure(&pools.crouch.run);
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
        if let Some(body) = self.world.entities.payload_mut(index) {
            body.stance_pools = Some(pools.clone());
            // Рендеру — блок ТОЙ стойки, в которой тело стоит (тот же пуш, что у `set_stance`).
            self.outbox
                .stance_pools
                .push((index, pools.for_stance(stance).clone()));
        }
        // Подсветка хода — `MP / mp_per_hex`, а цена только что сменилась (`set_gait`/`set_stance` гасят её той же парой).
        self.invalidate_move_range();
    }
}
