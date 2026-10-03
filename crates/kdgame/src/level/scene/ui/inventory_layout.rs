//! Интерфейс: раскладка инвентаря, земли и торговли.

use crate::level::scene::*;

impl GameScene {
    /// Запоминает [`InventoryUi::slot_table`]: читается один раз и держится до конца уровня — роль `dword_7111F0` оригинала (`InventoryFormImp3::ctor` и `ShopFormImp::ctor` читают ОДИН глобал, а не перепарсивают файл при каждом открытии экрана).
    pub(in crate::level::scene) fn ensure_inventory_slot_table(&mut self) {
        if self.inventory.slot_table.is_some() {
            return;
        }
        match crate::logic::slots::SlotTable::load(&self.level.assets, "InventorySlots") {
            Ok(table) => self.inventory.slot_table = Some(table),
            // Отказ загрузки ресурса — диагностика, в ленту не идёт.
            Err(error) => self.tech_note(format!("InventorySlots.txt не загрузился: {error}")),
        }
    }

    /// Собственная сетка слотов `InventoryScreen` для ВЫБРАННОГО тела: [`crate::logic::slot_view::SlotLayout::build`] над [`InventoryUi::slot_table`], [`crate::logic::slots::INVENTORY_SLOT_BINDINGS`], [`crate::logic::death::Inventory`] тела и ответом [`Self::ground_under`] для `S_GROUND`. `None` без выбора или до первого [`Self::ensure_inventory_slot_table`] (её надо звать первой — метод не зовёт нарочно: он берёт `&self`, и вызывающему, которому рядом нужен [`InventoryUi::held`] или другое поле `&self`, не нужно бороться с заимствованием ради загрузки таблицы, происходящей один раз).
    #[must_use]
    pub(in crate::level::scene) fn inventory_layout(
        &self,
    ) -> Option<crate::logic::slot_view::SlotLayout> {
        let table = self.inventory.slot_table.as_ref()?;
        let placement = self.try_body(self.world.selected?)?;
        let ground = self.ground_under(placement);
        // С памятью ячеек: иначе каждый кадр раскладывал бы заново first-fit'ом.
        Some(crate::logic::slot_view::SlotLayout::build_with_memory(
            table,
            &crate::logic::slots::INVENTORY_SLOT_BINDINGS,
            &placement.inventory,
            &ground,
            &self.level.item_tables,
            &self.inventory.cells,
        ))
    }

    /// Источник `S_GROUND`: что нашёл бы [`Self::pick_up_from_ground`] под `placement` по тому же правилу — предметы в радиусе 2.0 мировых единицы от центра гекса бойца (`UsualGround`/`sub_569660`+`sub_53BC50`+`sub_546BE0`), не только гекс под ногами. ⚠️ Не ВСЁ, что показал бы настоящий `S_GROUND`: прилавок `S_TRADE` рынка — отдельный источник (строка `None`-группы в [`crate::logic::slots::TRADE_SLOT_BINDINGS`]); и `self.objects.drops` читается заново на каждый вызов — дёшево (реестр дропа уровня — десятки записей).
    #[must_use]
    pub(in crate::level::scene) fn ground_under(
        &self,
        placement: &PopulationPlacement,
    ) -> Vec<carried::Carried> {
        // Пока открыто ОКНО контейнера, нижняя полка — ПОЛКА ЯЩИКА (`StoreBoxGround2` вместо `UsualGround`, `sub_5729A0` → `sub_550850`), а не пол под ногами. Остаток ([`InventoryUi::storebox`]) живёт дольше экрана.
        if self.inventory.storebox_open {
            if let Some(state) = &self.inventory.storebox {
                return state.items.clone();
            }
        }
        self.ground_entries_under(placement)
            .into_iter()
            .map(|(_, item)| item)
            .collect()
    }

    /// Фильтр [`Self::ground_under`] с индексом записи [`crate::logic::death::WorldDrops`] при каждом предмете — индекс, которого `SlotLayout::build` не видит (получает обычный `Vec`), и единственное, что нужно [`Self::click_inventory_slot`], чтобы реально ВЫНУТЬ предмет из реестра, а не просто показать. k-я запись здесь по построению тот же предмет, что показывает k-й слот [`Self::ground_under`]: оба идут по `self.objects.drops.iter()` в том же порядке по тому же фильтру, и между двумя вызовами одного клика ([`Self::inventory_layout`], затем этот) реестр не меняется.
    #[must_use]
    pub(in crate::level::scene) fn ground_entries_under(
        &self,
        placement: &PopulationPlacement,
    ) -> Vec<(usize, carried::Carried)> {
        // Индексы активной полки ящика — позиции в [`InventoryUi::storebox`], не в [`WorldObjects::drops`]; [`Self::take_from_ground`] читает их той же веткой.
        if self.inventory.storebox_open {
            if let Some(state) = &self.inventory.storebox {
                return state
                    .items
                    .iter()
                    .enumerate()
                    .map(|(index, item)| (index, item.clone()))
                    .collect();
            }
        }
        // Пока открыто окно полки ТРУПА (`sub_572110` → `sub_550E90`, `UsualGround` окна центрирован на subject формы — труп, `sub_587FB0` `this+16`), нижняя полка — ЗЕМЛЯ ВОКРУГ ТРУПА. Радиус тот же предикат [`Self::within_ground_shelf_radius`] (2.0, `sub_569660` `0x40000000`), что у Z-полки: отличается только ЦЕНТР. Индексы — настоящие записи реестра.
        if let Some(shelf) = &self.inventory.corpse_shelf {
            let center = shelf.center;
            return self
                .objects
                .drops
                .iter()
                .filter(|(_, ground)| Self::within_ground_shelf_radius(center, ground.position))
                .map(|(entry, ground)| (entry, ground.item.clone()))
                .collect();
        }
        let standing =
            crate::logic::hex::world_to_hex_coords(placement.position[0], placement.position[1]);
        let center = self.standing_hex_center(standing);
        self.objects
            .drops
            .iter()
            .filter(|(_, ground)| Self::within_ground_shelf_radius(center, ground.position))
            .map(|(entry, ground)| (entry, ground.item.clone()))
            .collect()
    }

    /// Центр гекса бойца для полки пола: у оригинала читается из геометрической таблицы карты (`sub_546900` → гекс владельца → `sub_546BE0` берёт центр из таблицы, stride 56, поля +0/+4). Порт берёт ТАБЛИЧНЫЙ центр из своей копии `.grid` (`Hex::center`); без сетки (уровень без `.grid`, который оригинал вовсе не грузит) — формулу `hex_to_world`, корпусно совпадающую с табличными центрами. `standing` вне карты даёт формульный центр без паники на отрицательных координатах.
    pub(in crate::level::scene) fn standing_hex_center(&self, standing: (i32, i32)) -> [f32; 3] {
        if let (Ok(x), Ok(y)) = (usize::try_from(standing.0), usize::try_from(standing.1)) {
            if let Some(hex) = self
                .world
                .sealed_grid
                .as_ref()
                .and_then(|grid| grid.hex(x, y))
            {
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

    /// Предикат полки пола — «предмет в радиусе 2.0 мировых единицы от центра гекса бойца», строго (`[ДИЗ 0x546C31] comiss xmm0, xmm1; seta`: `radius² > dx²+dy²`, ровно 2.0 не проходит), в плоскости x/y. Радиус и маску классов 2047 пишет в предикат инициализация итератора `UsualGroundItor` — `sub_569660`: `push 0x7ff`, `mov dword ptr [esp], 0x40000000` (=2.0f) перед `sub_545330`; сам предикат — `ThingDetails::CircleIterateCondition` (`sub_53BC50`), позиция предмета — позиция его сценического объекта, то есть РАССЕЯННОЕ место, где модель реально лежит (`sub_5469C0`; рассеяние ±0.45 — `sub_546160`). Проверяется точный f32-квадрат, как у оригинала, без `sqrt`.
    pub(in crate::level::scene) fn within_ground_shelf_radius(
        center: [f32; 3],
        position: [f32; 3],
    ) -> bool {
        let dx = position[0] - center[0];
        let dy = position[1] - center[1];
        const GROUND_SHELF_RADIUS: f32 = 2.0;
        GROUND_SHELF_RADIUS * GROUND_SHELF_RADIUS > dx * dx + dy * dy
    }

    /// Запоминает [`TradeUi::slot_table`] — `TradeSlots.txt`, та же дисциплина «грузить раз», что [`Self::ensure_inventory_slot_table`] у `InventorySlots.txt` (половина `dword_7111F0` конструктора `ShopFormImp`).
    pub(in crate::level::scene) fn ensure_trade_slot_table(&mut self) {
        if self.trade.slot_table.is_some() {
            return;
        }
        match crate::logic::slots::SlotTable::load(&self.level.assets, "TradeSlots") {
            Ok(table) => self.trade.slot_table = Some(table),
            // Отказ загрузки ресурса — диагностика, в ленту не идёт.
            Err(error) => self.tech_note(format!("TradeSlots.txt не загрузился: {error}")),
        }
    }

    /// Запоминает [`TradeUi::trader_table`] — `Scripts/Logic/traders.txt`, читается раз по той же причине, что [`Self::ensure_trade_slot_table`]: `buy`/`sell` ([`Self::trade_buy`]/[`Self::trade_sell`]) на каждом клике нужны [`crate::logic::trade::TraderInfo::trades`] и его карта факторов, а не сырой текст `traders.txt`.
    pub(in crate::level::scene) fn ensure_trader_table(&mut self) {
        if self.trade.trader_table.is_some() {
            return;
        }
        match crate::logic::trade::TraderTable::load(&self.level.assets) {
            Ok(table) => self.trade.trader_table = Some(table),
            // Отказ загрузки ресурса — диагностика, в ленту не идёт.
            Err(error) => self.tech_note(format!("traders.txt не загрузился: {error}")),
        }
    }

    /// С каким торговцем `TradeScreen` торгует — тот, к которому подошёл боец. Закрывает прежнее решение порта (`trader_stock.keys().next()` — первый посаженный торговец уровня, пометка «решение порта, не реверс»: путь клика к `ShopFormImp::ctor` считался непрослеживаемым). Он прослеживается: у `sub_550E90` (`0x550E90`, открыватель экрана) во всём образе РОВНО ОДИН вызывающий — `sub_572110` (`0x572110`), визитор торговца, вызванный `TraderEntity::Accept` (`0x5AFC70`, слот 2) на КОНКРЕТНОЙ сущности: торговец — аргумент, и порт его носит ([`TradeUi::with`]). `None`, пока ни к одному торговцу не подошли: на уровне без торговцев, до первого клика и сразу после закрытия экрана.
    #[must_use]
    pub(in crate::level::scene) fn trade_partner(&self) -> Option<usize> {
        self.trade.with
    }

    /// [`crate::logic::trade::TraderInfo`] партнёра [`Self::trade_partner`] — колонка торговца, нужная [`crate::logic::trade::buy_price`]/[`sell_price`]/[`buy`]/[`sell_all`]; ищется по `sys_name` тела ([`PopulationPlacement::sys_name`], у [`Section::Traders`] это и есть заголовок колонки `traders.txt`, [`spawn_runtime`]: `PlacedCharacter::person`). `None` до [`Self::ensure_trader_table`], без торговца на уровне или (на шипнутых данных не встречалось) у торговца с `people`, которого нет в таблице.
    #[must_use]
    pub(in crate::level::scene) fn trade_partner_info(
        &self,
    ) -> Option<&crate::logic::trade::TraderInfo> {
        let index = self.trade_partner()?;
        let sys_name = &self.try_body(index)?.sys_name;
        self.trade.trader_table.as_ref()?.get(sys_name)
    }

    /// Собственная сетка слотов `TradeScreen` — в ДВА прохода [`crate::logic::slot_view::SlotLayout::build`]: функция берёт ровно ОДИН срез `ground` на все привязки с `strategy.group == None`, а в [`crate::logic::slots::TRADE_SLOT_BINDINGS`] таких строк ДВЕ (`S_TRADE`, `S_GROUND`), у [`crate::logic::slots::INVENTORY_SLOT_BINDINGS`] была одна. Сделано здесь, швом над публичным API `slot_view`, а не в модуле — тот закончен и доказан.
    /// Проход один — `S_TRADE` отдельно, `ground` = [`TradeUi::counter`]; проход два — все остальные строки (`S_GROUND` … `S_HEAD`), `ground` = [`Self::ground_under`] ВЫБРАННОГО тела, как у [`Self::inventory_layout`]. Векторы `groups` склеиваются в порядке [`crate::logic::slots::TRADE_SLOT_BINDINGS`] (`0` — `S_TRADE`, `1` — `S_GROUND`, `2..9` — семь карманов), и [`crate::logic::slot_view::SlotItem::group`] каждого предмета переписывается: `build` второго прохода нумерует группы `0..8` (не зная, что это не весь экран), и без правки поле читалось бы на единицу меньше. Сегодня его никто не читает ([`crate::logic::slot_view::SlotLayout::hit`] сам пересчитывает индекс группы обходом `groups`), но неверное значение хуже того, которого просто никто пока не требует.
    /// `None` при тех же трёх условиях, что [`Self::inventory_layout`]: таблица не загружена, тело не выбрано или (новое) на уровне нет торговца ([`Self::trade_partner`]).
    /// Ниже — док метода «путь картинки текущего товара и прямоугольник, в котором её центрирует оригинал»: прямоугольник — регион ТЕКСТОВОГО виджета `commodity` того же экрана; иконку движок создаёт кодом (`sub_488BD0` → `sub_488AD0`, имя `"commodity_item"`), а бокс берёт у виджета по имени (`0x489A2C`); см. [`Self::interface_overlay`].
    #[must_use]
    pub(in crate::level::scene) fn trade_commodity_icon(
        &self,
    ) -> Option<(String, crate::level::ui::Rect)> {
        // Иконка НАСТОЯЩЕГО экземпляра полки, а не пересобранного из имени завода предмета.
        let item = self.trade_selected_item()?;
        let icon = crate::logic::slot_view::icon_path(item, &self.level.item_tables)?;
        let screen = self.ui.in_game_screens.get("TradeScreen")?;
        let widget = screen.widget("commodity")?;
        let (left, top, right, bottom) = widget.region.bounds();
        // Регион виджета хранится ОТНОСИТЕЛЬНО начала листа, а лист стоит по центру устройства ([`crate::logic::screens::center_child_screen`]): прибавляем его угол, как `Widget::RecalcAbsolute` (слот 38) оригинала.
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
        let table = self.trade.slot_table.as_ref()?;
        self.trade_partner()?;
        let placement = self.try_body(self.world.selected?)?;
        let ground = self.ground_under(placement);
        let empty_inventory: crate::logic::death::Inventory<carried::Carried> =
            crate::logic::death::Inventory::new();
        // Обе половины строятся С ПАМЯТЬЮ. Прилавок идёт первым, поэтому его номера групп совпадают со склеенными; карманам нужна та же память, сдвинутая на длину прилавка (`CellMemory::rebased` — портовая сантехника склейки, не факт оригинала). Прилавок — лоты [`CounterLot`], раскладке нужен срез предметов: снимается покомпонентно (прилавок мал, клоны дёшевы относительно кадра).
        let counter_items: Vec<carried::Carried> = self
            .trade
            .counter
            .iter()
            .map(|lot| lot.item.clone())
            .collect();
        let counter = crate::logic::slot_view::SlotLayout::build_with_memory(
            table,
            &crate::logic::slots::TRADE_SLOT_BINDINGS[..1],
            &empty_inventory,
            &counter_items,
            &self.level.item_tables,
            &self.trade.cells,
        );
        let pockets = crate::logic::slot_view::SlotLayout::build_with_memory(
            table,
            &crate::logic::slots::TRADE_SLOT_BINDINGS[1..],
            &placement.inventory,
            &ground,
            &self.level.item_tables,
            &self.trade.cells.rebased(counter.groups.len()),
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

    /// Список товаров ТЕКУЩЕЙ вкладки — набор категорий [`TRADE_TABS`]`[`[`UiRoot::screen_page`]`]`, отфильтрованный по [`Body::stock`] партнёра [`Self::trade_partner`]. Пусто (не фолбэк-список) без торговца, без товара или при `screen_page`, которого `TradeScreen` сам не рождает (`>= 5`; достижимо лишь индексом страницы другого экрана, переживающим переключение, чему мешает сброс в [`Self::open_screen`]).
    /// Это список РАЗЛИЧНЫХ товаров вкладки. Полка держит ЭКЗЕМПЛЯРЫ ([`Body::stock`]), но строка списка покупки — ТОВАР, не экземпляр: список схлопывается по `sys_name` в порядке первого вхождения — один индекс (первый экземпляр) на различный товар. Сверка с оригиналом (кэш `~/.cache/kdr-recon/kdgame`): список покупки — `std::map` с компаратором `sub_513BF0` → `sub_536350` (тип, `sys_name`, дискриминатор), листание слотов 1/3/4 (`sub_588200`/`5883C0`/`5886C0`) ходит `lower_bound`/`upper_bound` по нему — то есть по РАЗЛИЧНЫМ записям, а `quantity` — счётчик экземпляров, не строк (виджет и не прыгает при покупке). Категория экземпляра выводится [`crate::logic::trade::TradeCategory::of_carried`]. Товары без имени (`Carried::Money`, на полке не бывают) не схлопываются — у каждого свой индекс.
    #[must_use]
    pub(in crate::level::scene) fn trade_tab_stock(&self) -> Vec<usize> {
        let Some(trader) = self.trade_partner() else {
            return Vec::new();
        };
        let Some(stock) = self.body_stock(trader) else {
            return Vec::new();
        };
        let categories = TRADE_TABS
            .get(self.ui.screen_page)
            .map_or(&[][..], |(_, categories)| *categories);
        let mut seen: Vec<&str> = Vec::new();
        let mut rows: Vec<usize> = Vec::new();
        for (index, item) in stock.iter().enumerate() {
            if !crate::logic::trade::TradeCategory::of_carried(item)
                .is_some_and(|category| categories.contains(&category))
            {
                continue;
            }
            // Первый экземпляр различного товара: цена/иконка/описание читаются с него ([`Self::trade_selected_item`]); остальные экземпляры того же имени в строку не превращаются — они в `quantity`.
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

    /// Подсвеченная строка вкладки — ПОЗИЦИЯ ТОВАРА, на которую указывает [`TradeUi::selected`], зажатая длиной [`Self::trade_tab_stock`], а не удерживаемая в диапазоне на каждой записи: список сжимается из-под индекса только когда `buy` забирает ПОСЛЕДНИЙ экземпляр товара. `None` на пустой вкладке.
    #[must_use]
    pub(in crate::level::scene) fn trade_selected_index(&self) -> Option<usize> {
        let list = self.trade_tab_stock();
        let len = list.len();
        if len == 0 {
            return None;
        }
        list.into_iter().nth(self.trade.selected.min(len - 1))
    }

    /// НАСТОЯЩИЙ экземпляр под выделением списка покупки: цена (`cost`/`buy_price`) и сама покупка обязаны читать один и тот же предмет (`sub_5888C0` считает цену на вещи, которую потом и передаёт игроку). Строка — различный товар (см. [`Self::trade_tab_stock`]); здесь это ПЕРВЫЙ экземпляр этого `sys_name` на полке. Цена по имени у всех экземпляров одна, так что цена строки корректна, пока `quantity > 0`.
    #[must_use]
    pub(in crate::level::scene) fn trade_selected_item(&self) -> Option<&carried::Carried> {
        let index = self.trade_selected_index()?;
        let trader = self.trade_partner()?;
        self.body_stock(trader)?.get(index)
    }

    /// ≙ `sub_45CDC0(gameScreen, экран, 5)` + `sub_45CC10` `case 5`: поставить каждый внутриигровой экран туда, где его держит `GameScreen`. Все — дети `GameScreen` с меткой `center` (`sub_461C70` регистрирует каждого одним вызовом), поэтому каждый ставится ЦЕЛИКОМ и ничего внутри не двигается: [`crate::logic::screens::center_child_screen`]. Прежний `apply_anchors` по каждому листу на окне реплики `500×300` давал рамку в углу, текст посреди экрана и кнопку в углу экрана.
    /// Четыре листа `JournalScreen` (`JournalSheet`/`DatabaseSheet`/`NavigationSheet`/`NewsSheet`) пропускаются: у оригинала они дети ЖУРНАЛА, а не `GameScreen` (`sub_46ECB0` кладёт все четыре через `sub_45CDC0`) и едут вместе с ним — их рисует [`Self::interface_overlay`] со смещением журнала. Раньше пропускались только три вкладки ([`JOURNAL_TABS`]), `NewsSheet` центрировался в устройстве и уезжал с авторского места — «текст новости справа-внизу поверх игры».
    /// Отдельный метод, а не строки внутри отрисовки: раскладка и клик обязаны договориться ([`Self::debug_screen_click`] зовёт ровно это).
    pub(in crate::level::scene) fn layout_in_game_screens(&mut self, width: i32, height: i32) {
        for (name, screen) in &mut self.ui.in_game_screens {
            if JOURNAL_SHEETS.contains(&name.as_str()) {
                continue;
            }
            crate::logic::screens::center_child_screen(screen, width, height);
        }
    }
}
