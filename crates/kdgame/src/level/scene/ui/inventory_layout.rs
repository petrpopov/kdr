//! Интерфейс: раскладка инвентаря, земли и торговли.

use crate::level::scene::*;

impl GameScene {
    /// M8/B3-1: memoizes [`Self::inventory_slot_table`] — read once, kept for the rest of the
    /// level, exactly the role `dword_7111F0` plays in the original
    /// (`InventoryFormImp3::ctor`/`ShopFormImp::ctor` both read the SAME global rather than
    /// re-parsing the file every time a screen opens).
    pub(in crate::level::scene) fn ensure_inventory_slot_table(&mut self) {
        if self.inventory_slot_table.is_some() {
            return;
        }
        match crate::logic::slots::SlotTable::load(&self.assets, "InventorySlots") {
            Ok(table) => self.inventory_slot_table = Some(table),
            // Отказ загрузки ресурса — диагностика, в ленту не идёт.
            Err(error) => self.tech_note(format!("InventorySlots.txt не загрузился: {error}")),
        }
    }

    /// M8/B3-1: `InventoryScreen`'s own slot grid for the SELECTED body —
    /// [`crate::logic::slot_view::SlotLayout::build`] over [`Self::inventory_slot_table`],
    /// [`crate::logic::slots::INVENTORY_SLOT_BINDINGS`], the body's own
    /// [`crate::logic::death::Inventory`] and [`Self::ground_under`]'s answer for `S_GROUND`.
    ///
    /// `None` with nobody selected, or before [`Self::ensure_inventory_slot_table`] has ever run
    /// (call it first — this method does not, on purpose: it borrows `&self`, so a caller that
    /// also wants [`Self::held_item`] or another `&self` field alongside its result does not
    /// have to fight the borrow checker for a table load that only ever needs to happen once).
    #[must_use]
    pub(in crate::level::scene) fn inventory_layout(
        &self,
    ) -> Option<crate::logic::slot_view::SlotLayout> {
        let table = self.inventory_slot_table.as_ref()?;
        let placement = self.try_body(self.selected?)?;
        let ground = self.ground_under(placement);
        // Блок A: с памятью ячеек -- иначе каждый кадр раскладывал бы заново first-fit'ом.
        Some(crate::logic::slot_view::SlotLayout::build_with_memory(
            table,
            &crate::logic::slots::INVENTORY_SLOT_BINDINGS,
            &placement.inventory,
            &ground,
            &self.item_tables,
            &self.inventory_cells,
        ))
    }

    /// M8/B3-1: `S_GROUND`'s own source — what [`Self::pick_up_from_ground`] would find under
    /// `placement`, by the exact same rule (предметы в радиусе 2.0 мировых
    /// единицы от центра гекса бойца, `UsualGround`/`sub_569660`+`sub_53BC50`+`sub_546BE0` --
    /// не только гекс под ногами).
    ///
    /// ⚠️ Not the WHOLE of what a real `S_GROUND` would ever show: the market's own `S_TRADE`
    /// counter is a later task ([`crate::logic::slots::TRADE_SLOT_BINDINGS`]'s `None`-group row
    /// needs its own source, not this one), and this reads `self.world_drops` fresh on every call
    /// rather than caching it, which is deliberately cheap enough not to need caching (a level's
    /// dropped-item registry stays in the tens of entries, not thousands).
    #[must_use]
    pub(in crate::level::scene) fn ground_under(
        &self,
        placement: &PopulationPlacement,
    ) -> Vec<carried::Carried> {
        // Пока открыто ОКНО контейнера, нижняя полка -- ПОЛКА ЯЩИКА
        // (`StoreBoxGround2` вместо `UsualGround`, `sub_5729A0` -> `sub_550850`), а не
        // пол под ногами. Сам остаток ([`Self::storebox`)] живёт дольше экрана.
        if self.storebox_open {
            if let Some(state) = &self.storebox {
                return state.items.clone();
            }
        }
        self.ground_entries_under(placement)
            .into_iter()
            .map(|(_, item)| item)
            .collect()
    }

    /// M8/B3-2: [`Self::ground_under`]'s own filter, but keeping the
    /// [`crate::logic::death::WorldDrops`] entry index alongside each item -- the index
    /// `SlotLayout::build` cannot see (it only ever gets [`Self::ground_under`]'s plain `Vec`), and
    /// the one thing [`Self::click_inventory_slot`] needs to actually LIFT a ground item out of the
    /// registry rather than merely display it. The k-th entry here is, by construction, the same
    /// item [`Self::ground_under`]'s k-th slot shows -- both walk `self.world_drops.iter()` in the
    /// same order over the same filter, and nothing mutates the registry between the two calls a
    /// single click makes (`Self::inventory_layout` then this).
    #[must_use]
    pub(in crate::level::scene) fn ground_entries_under(
        &self,
        placement: &PopulationPlacement,
    ) -> Vec<(usize, carried::Carried)> {
        // Индексы активной полки ящика -- позиции в [`Self::storebox`], не в
        // [`Self::world_drops`]; [`Self::take_from_ground`] читает их той же веткой.
        if self.storebox_open {
            if let Some(state) = &self.storebox {
                return state
                    .items
                    .iter()
                    .enumerate()
                    .map(|(index, item)| (index, item.clone()))
                    .collect();
            }
        }
        // Пока открыто окно полки ТРУПА (`sub_572110` -> `sub_550E90`,
        // `UsualGround` окна центрирован на subject формы -- труп, `sub_587FB0`
        // `this+16`), нижняя полка -- ЗЕМЛЯ ВОКРУГ ТРУПА. Радиус -- тот же предикт
        // [`Self::within_ground_shelf_radius`] (2.0, `sub_569660` `0x40000000`), что у
        // Z-полки: отличается только ЦЕНТР. Индексы -- настоящие записи реестра.
        if let Some(shelf) = &self.corpse_shelf {
            let center = shelf.center;
            return self
                .world_drops
                .iter()
                .filter(|(_, ground)| Self::within_ground_shelf_radius(center, ground.position))
                .map(|(entry, ground)| (entry, ground.item.clone()))
                .collect();
        }
        let standing =
            crate::logic::hex::world_to_hex_coords(placement.position[0], placement.position[1]);
        let center = self.standing_hex_center(standing);
        self.world_drops
            .iter()
            .filter(|(_, ground)| Self::within_ground_shelf_radius(center, ground.position))
            .map(|(entry, ground)| (entry, ground.item.clone()))
            .collect()
    }

    /// Центр гекса бойца для полки пола — у оригинала он читается из
    /// геометрической таблицы карты (`sub_546900` -> гекс владельца -> `sub_546BE0` берёт
    /// центр из таблицы, stride 56, поля +0/+4). Порт берёт ТАБЛИЧНЫЙ центр из своей
    /// копии `.grid` (`Hex::center`); без сетки (уровень без `.grid`, который оригинал
    /// вовсе не грузит) — формулу `hex_to_world`, корпусно совпадающую с табличными
    /// центрами. `standing` вне карты даёт формульный центр без паники на отрицательных
    /// координатах.
    pub(in crate::level::scene) fn standing_hex_center(&self, standing: (i32, i32)) -> [f32; 3] {
        if let (Ok(x), Ok(y)) = (usize::try_from(standing.0), usize::try_from(standing.1)) {
            if let Some(hex) = self.sealed_grid.as_ref().and_then(|grid| grid.hex(x, y)) {
                return hex.center;
            }
        }
        let odd_row_shift = if standing.1 & 1 == 1 { 0.5 } else { 0.0 };
        [
            standing.0 as f32 + odd_row_shift,
            standing.1 as f32 * crate::logic::hex::HEX_STEP_Y,
            0.0,
        ]
    }

    /// Предикат полки пола — «предмет в радиусе 2.0 мировых единицы от центра
    /// гекса бойца», строго (`[ДИЗ 0x546C31] comiss xmm0, xmm1; seta`: `radius² > dx²+dy²`,
    /// ровно 2.0 не проходит), в плоскости x/y. Радиус и маску классов 2047 в предикат
    /// пишет инициализация итератора `UsualGroundItor` — `sub_569660`: `push 0x7ff`,
    /// `mov dword ptr [esp], 0x40000000` (=2.0f) перед `sub_545330`; сам предикат —
    /// `ThingDetails::CircleIterateCondition` (`sub_53BC50`), позиция предмета — позиция
    /// его сценического объекта, то есть РАССЕЯННОЕ место, где модель реально лежит
    /// (`sub_5469C0`; рассеяние ±0.45 — `sub_546160`). Проверяется точный f32-квадрат,
    /// как в оригинале, без `sqrt`.
    pub(in crate::level::scene) fn within_ground_shelf_radius(
        center: [f32; 3],
        position: [f32; 3],
    ) -> bool {
        let dx = position[0] - center[0];
        let dy = position[1] - center[1];
        const GROUND_SHELF_RADIUS: f32 = 2.0;
        GROUND_SHELF_RADIUS * GROUND_SHELF_RADIUS > dx * dx + dy * dy
    }

    /// M8/B3-3: memoizes [`Self::trade_slot_table`] — `TradeSlots.txt`, the same load-once
    /// discipline [`Self::ensure_inventory_slot_table`] applies to `InventorySlots.txt`
    /// (`ShopFormImp::ctor`'s own half of `dword_7111F0`).
    pub(in crate::level::scene) fn ensure_trade_slot_table(&mut self) {
        if self.trade_slot_table.is_some() {
            return;
        }
        match crate::logic::slots::SlotTable::load(&self.assets, "TradeSlots") {
            Ok(table) => self.trade_slot_table = Some(table),
            // Отказ загрузки ресурса — диагностика, в ленту не идёт.
            Err(error) => self.tech_note(format!("TradeSlots.txt не загрузился: {error}")),
        }
    }

    /// M8/B3-3: memoizes [`Self::trader_table`] — `Scripts/Logic/traders.txt`, read once for the
    /// SAME reason [`Self::ensure_trade_slot_table`] reads its own file once: `buy`/`sell`
    /// (`Self::trade_buy`/`Self::trade_sell`) need [`crate::logic::trade::TraderInfo::trades`] and
    /// its factor map on every click, not the raw `traders.txt` text.
    pub(in crate::level::scene) fn ensure_trader_table(&mut self) {
        if self.trader_table.is_some() {
            return;
        }
        match crate::logic::trade::TraderTable::load(&self.assets) {
            Ok(table) => self.trader_table = Some(table),
            // Отказ загрузки ресурса — диагностика, в ленту не идёт.
            Err(error) => self.tech_note(format!("traders.txt не загрузился: {error}")),
        }
    }

    /// Блок C: с каким торговцем `TradeScreen` торгует — **тот, к которому подошёл боец**.
    ///
    /// Это ЗАКРЫТИЕ прежнего решения порта. До блока C здесь стояло `trader_stock.keys().next()` —
    /// первый посаженный торговец уровня — с честной пометкой «решение порта, не реверс»: считалось,
    /// что путь клика к `ShopFormImp::ctor` в корпусе не прослеживается. Он прослеживается:
    /// у `sub_550E90` (`0x550E90`, открыватель экрана) во всём образе **ровно один вызывающий** —
    /// `sub_572110` (`0x572110`), визитор торговца, вызванный `TraderEntity::Accept` (`0x5AFC70`,
    /// слот 2) на КОНКРЕТНОЙ сущности. Значит торговец — аргумент, и порт его теперь тоже носит
    /// ([`Self::trade_with`]).
    ///
    /// `None`, пока ни к одному торговцу не подошли: на уровне без торговцев, до первого клика, и
    /// сразу после закрытия экрана.
    #[must_use]
    pub(in crate::level::scene) fn trade_partner(&self) -> Option<usize> {
        self.trade_with
    }

    /// M8/B3-3: [`Self::trade_partner`]'s own [`crate::logic::trade::TraderInfo`] — the trader
    /// column [`crate::logic::trade::buy_price`]/[`sell_price`]/[`buy`]/[`sell_all`] all need,
    /// looked up by the traded-with body's OWN `sys_name`
    /// ([`PopulationPlacement::sys_name`], which for a [`Section::Traders`] body IS the
    /// `traders.txt` column header — [`spawn_runtime`]'s own doc: `PlacedCharacter::person`).
    /// `None` before [`Self::ensure_trader_table`] has run, with no trader on the level, or (never
    /// observed on shipped data) a trader whose `people` name the table itself does not carry.
    #[must_use]
    pub(in crate::level::scene) fn trade_partner_info(
        &self,
    ) -> Option<&crate::logic::trade::TraderInfo> {
        let index = self.trade_partner()?;
        let sys_name = &self.try_body(index)?.sys_name;
        self.trader_table.as_ref()?.get(sys_name)
    }

    /// M8/B3-3: `TradeScreen`'s own slot grid — built in TWO passes over
    /// [`crate::logic::slot_view::SlotLayout::build`], because that function takes exactly ONE
    /// `ground` slice for every binding whose `strategy.group` is `None`, and
    /// [`crate::logic::slots::TRADE_SLOT_BINDINGS`] has TWO such rows (`S_TRADE`, `S_GROUND`)
    /// where [`crate::logic::slots::INVENTORY_SLOT_BINDINGS`] only ever had one. Done here, as a
    /// screen-specific seam over `slot_view`'s public API, rather than in that module itself —
    /// M8/B3-1 is done and proven and this task does not reopen it.
    ///
    /// Pass one is `S_TRADE` alone, fed [`Self::trade_counter`] as its `ground`; pass two is every
    /// other row (`S_GROUND` through `S_HEAD`), fed the SELECTED body's own [`Self::ground_under`]
    /// exactly the way [`Self::inventory_layout`] is. The two `groups` vectors are then
    /// concatenated in [`crate::logic::slots::TRADE_SLOT_BINDINGS`]'s own order — `0` is
    /// `S_TRADE`, `1` is `S_GROUND`, `2..9` are the body's seven pockets — with every item's own
    /// [`crate::logic::slot_view::SlotItem::group`] rewritten to match: pass two's own `build`
    /// numbers its groups `0..8` (unaware it is not the whole screen), so left alone that field
    /// would read one short of where the item actually lives after the concatenation. Nothing in
    /// this port reads that field today ([`crate::logic::slot_view::SlotLayout::hit`] recomputes
    /// its own group index by walking `groups` itself), but a value that is simply wrong is worse
    /// than one nobody happens to need yet.
    ///
    /// `None` under the same three conditions [`Self::inventory_layout`] is: no table loaded yet,
    /// no body selected, or (new here) no trader on this level at all ([`Self::trade_partner`]).
    /// M8/B3-4: путь картинки текущего товара и прямоугольник, в котором её центрирует оригинал.
    ///
    /// Прямоугольник — регион ТЕКСТОВОГО виджета `commodity` того же экрана: иконку движок
    /// создаёт кодом (`sub_488BD0` → `sub_488AD0`, имя `"commodity_item"`), а бокс берёт у
    /// виджета по имени (`0x489A2C`). См. комментарий на месте отрисовки в
    /// [`Self::interface_overlay`].
    #[must_use]
    pub(in crate::level::scene) fn trade_commodity_icon(
        &self,
    ) -> Option<(String, crate::level::ui::Rect)> {
        // Иконка НАСТОЯЩЕГО экземпляра полки, а не пересобранного
        // из имени завода предмета.
        let item = self.trade_selected_item()?;
        let icon = crate::logic::slot_view::icon_path(item, &self.item_tables)?;
        let screen = self.in_game_screens.get("TradeScreen")?;
        let widget = screen.widget("commodity")?;
        let (left, top, right, bottom) = widget.region.bounds();
        // **L1:** регион виджета хранится ОТНОСИТЕЛЬНО начала листа, а лист стоит по центру
        // устройства ([`crate::logic::screens::center_child_screen`]) — прибавляем его угол, как
        // это делает `Widget::RecalcAbsolute` (слот 38) в оригинале.
        let (origin_x, origin_y) = screen.origin();
        Some((
            icon,
            [
                left + origin_x,
                top + origin_y,
                right + origin_x,
                bottom + origin_y,
            ],
        ))
    }

    #[must_use]
    pub(in crate::level::scene) fn trade_layout(
        &self,
    ) -> Option<crate::logic::slot_view::SlotLayout> {
        let table = self.trade_slot_table.as_ref()?;
        self.trade_partner()?;
        let placement = self.try_body(self.selected?)?;
        let ground = self.ground_under(placement);
        let empty_inventory: crate::logic::death::Inventory<carried::Carried> =
            crate::logic::death::Inventory::new();
        // Блок A: обе половины строятся С ПАМЯТЬЮ. Прилавок идёт первым, поэтому его номера
        // групп совпадают со склеенными; карманам нужна та же память, сдвинутая на длину прилавка
        // (`CellMemory::rebased`'s own doc -- это портовая сантехника склейки, не факт оригинала).
        // Прилавок теперь лоты [`CounterLot`]; раскладке нужен срез
        // предметов — снимается покомпонентно (прилавок мал, клоны дешевы относительно кадра).
        let counter_items: Vec<carried::Carried> = self
            .trade_counter
            .iter()
            .map(|lot| lot.item.clone())
            .collect();
        let counter = crate::logic::slot_view::SlotLayout::build_with_memory(
            table,
            &crate::logic::slots::TRADE_SLOT_BINDINGS[..1],
            &empty_inventory,
            &counter_items,
            &self.item_tables,
            &self.trade_cells,
        );
        let pockets = crate::logic::slot_view::SlotLayout::build_with_memory(
            table,
            &crate::logic::slots::TRADE_SLOT_BINDINGS[1..],
            &placement.inventory,
            &ground,
            &self.item_tables,
            &self.trade_cells.rebased(counter.groups.len()),
        );
        let mut groups = counter.groups;
        for mut group in pockets.groups {
            let real_index = groups.len();
            for item in &mut group.items {
                item.group = real_index;
            }
            groups.push(group);
        }
        Some(crate::logic::slot_view::SlotLayout { groups })
    }

    /// M8/B3-3: the CURRENT tab's stock list — [`TRADE_TABS`]`[`[`Self::screen_page`]`]`'s
    /// category set, filtered over [`Self::trade_partner`]'s own [`Body::stock`] entry.
    /// Empty (not a fallback list) with no trader, no stock, or a `screen_page` `TradeScreen`
    /// itself never produces (`>= 5`) — the last one only reachable by another screen's page index
    /// surviving a switch, which [`Self::open_screen`]'s own reset already forecloses.
    ///
    /// **Сверена 2026-09-22: список РАЗЛИЧНЫХ товаров вкладки.**
    /// Полка держит ЭКЗЕМПЛЯРЫ ([`Body::stock`]), но строка списка покупки — это ТОВАР, а не
    /// экземпляр: список схлопывается по `sys_name` в порядке первого вхождения — один индекс
    /// (первый экземпляр) на различный товар. Сверка с оригиналом (кэш
    /// `~/.cache/kdr-recon/kdgame`): список покупки живёт в `std::map` с компаратором
    /// `sub_513BF0` → `sub_536350` (тип, `sys_name`, дискриминатор), листание слотов 1/3/4
    /// (`sub_588200`/`5883C0`/`5886C0`) ходит `lower_bound`/`upper_bound` по этому map'у —
    /// то есть по РАЗЛИЧНЫМ записям, а `quantity` — счётчик экземпляров, а не строк
    /// (виджет и не прыгает при покупке). Категория экземпляра выводится
    /// [`crate::logic::trade::TradeCategory::of_carried`]. Товары без имени (`Carried::Money`,
    /// на полке не бывают) не схлопываются — у каждого свой индекс.
    #[must_use]
    pub(in crate::level::scene) fn trade_tab_stock(&self) -> Vec<usize> {
        let Some(trader) = self.trade_partner() else {
            return Vec::new();
        };
        let Some(stock) = self.body_stock(trader) else {
            return Vec::new();
        };
        let categories = TRADE_TABS
            .get(self.screen_page)
            .map_or(&[][..], |(_, categories)| *categories);
        let mut seen: Vec<&str> = Vec::new();
        let mut rows: Vec<usize> = Vec::new();
        for (index, item) in stock.iter().enumerate() {
            if !crate::logic::trade::TradeCategory::of_carried(item)
                .is_some_and(|category| categories.contains(&category))
            {
                continue;
            }
            // Первый экземпляр различного товара — цена/иконка/описание читаются с него
            // ([`Self::trade_selected_item`]); остальные экземпляры того же имени в строку
            // не превращаются — они сидят в `quantity`.
            if let Some(name) = item.sys_name() {
                if seen.contains(&name) {
                    continue;
                }
                seen.push(name);
            }
            rows.push(index);
        }
        rows
    }

    /// M8/B3-3: the tab's own highlighted row — the STOCK POSITION [`Self::trade_selected`]
    /// points at, clamped to [`Self::trade_tab_stock`]'s current length rather than kept in
    /// range on every write, since that list shrinks out from under the index only when a
    /// `buy` takes the LAST instance of a goods. `None` on an empty tab.
    #[must_use]
    pub(in crate::level::scene) fn trade_selected_index(&self) -> Option<usize> {
        let list = self.trade_tab_stock();
        let len = list.len();
        if len == 0 {
            return None;
        }
        list.into_iter().nth(self.trade_selected.min(len - 1))
    }

    /// НАСТОЯЩИЙ экземпляр под выделением списка покупки — то, что
    /// цена (`cost`/`buy_price`) и сама покупка обязаны читать один и тот же предмет
    /// (`sub_5888C0` считает цену на вещи, которую потом же и передаёт игроку).
    ///
    /// Товарная модель (сверка 2026-09-22, см. [`Self::trade_tab_stock`]): строка —
    /// различный товар, здесь это ПЕРВЫЙ экземпляр этого `sys_name` на полке. Цена по имени
    /// у всех экземпляров одна, так что цена строки корректна, пока `quantity > 0`.
    #[must_use]
    pub(in crate::level::scene) fn trade_selected_item(&self) -> Option<&carried::Carried> {
        let index = self.trade_selected_index()?;
        let trader = self.trade_partner()?;
        self.body_stock(trader)?.get(index)
    }

    /// **L1** ≙ `sub_45CDC0(gameScreen, экран, 5)` + `sub_45CC10` `case 5`: поставить каждый
    /// внутриигровой экран туда, где его держит `GameScreen`.
    ///
    /// Все они — дети `GameScreen` с меткой `center` (`sub_461C70` регистрирует каждого одним и
    /// тем же вызовом), поэтому каждый ставится ЦЕЛИКОМ и ничего внутри не двигается:
    /// [`crate::logic::screens::center_child_screen`]. До L1 здесь по каждому листу гонялся
    /// `apply_anchors`, и на окне реплики `500×300` это давало рамку в углу, текст посреди экрана
    /// и кнопку в углу экрана — находки 1 и 2 живого прогона 2026-08-19.
    ///
    /// Четыре листа `JournalScreen` (`JournalSheet`/`DatabaseSheet`/`NavigationSheet`/
    /// `NewsSheet`) пропускаются: у оригинала они дети ЖУРНАЛА, а не `GameScreen`
    /// (`sub_46ECB0` кладёт все четыре через `sub_45CDC0`), и едут вместе с ним — их
    /// рисует [`Self::interface_overlay`] со смещением журнала. KDR-147-хвост
    /// (живой прогон 2026-09-21): раньше пропускались только три вкладки
    /// ([`JOURNAL_TABS`]), `NewsSheet` центрировался в устройстве и уезжал с
    /// авторского места — «текст новости справа-внизу поверх игры».
    ///
    /// Отдельный метод, а не строки внутри отрисовки, потому что раскладка и клик обязаны
    /// договориться: [`Self::debug_screen_click`] зовёт ровно это.
    pub(in crate::level::scene) fn layout_in_game_screens(&mut self, width: i32, height: i32) {
        for (name, screen) in &mut self.in_game_screens {
            if JOURNAL_SHEETS.contains(&name.as_str()) {
                continue;
            }
            crate::logic::screens::center_child_screen(screen, width, height);
        }
    }
}
