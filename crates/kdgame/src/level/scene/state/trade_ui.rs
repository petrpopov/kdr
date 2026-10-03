use crate::level::scene::*;
use crate::logic::placement::PopulationPlacement;

/// Торговля: память ячеек, таблицы слотов и торговца, прилавок, выбор, партнёр, ожидание и кошелёк.
pub(in crate::level::scene) struct TradeUi {
    /// То же для `TradeScreen`. Отдельно от [`InventoryUi::cells`]: индексы групп свои ([`crate::logic::slots::INVENTORY_SLOT_BINDINGS`] против [`crate::logic::slots::TRADE_SLOT_BINDINGS`]).
    pub(in crate::level::scene) cells: crate::logic::slot_view::CellMemory,
    /// `dword_70FBAC` — кошелёк отряда ([`crate::logic::trade::Purse`]); деньги сквозь `Take` (`sub_52C360`) — первый путь, который их зачисляет.
    pub(in crate::level::scene) purse: crate::logic::trade::Purse,
    /// `Scripts/interface/TradeSlots.txt`, читается лениво один раз, как [`InventoryUi::slot_table`] (`dword_7111F0` служит и `InventoryFormImp3::ctor`, и `ShopFormImp::ctor`).
    pub(in crate::level::scene) slot_table: Option<crate::logic::slots::SlotTable>,
    /// `Scripts/Logic/traders.txt`, лениво один раз, как [`TradeUi::slot_table`]. Не тянется из [`load_population`] вместе с [`LevelData::item_tables`] (тот же файл, `PeopleTables::traders`):
    /// `people` там давно вышел из области видимости, а второе чтение маленького файла дешевле переделки владения.
    pub(in crate::level::scene) trader_table: Option<crate::logic::trade::TraderTable>,
    /// Содержимое `S_TRADE` — предметы, выложенные игроком на продажу в этой сессии. Это область ПРОДАЖИ, не склад торговца ([`crate::logic::slots::TRADE_SLOT_BINDINGS`]):
    /// за декоратором `S_TRADE` (`MarketSlotDecorator`) нет `Inventory`, как и за землёй (`S_GROUND`, [`WorldObjects::drops`]); очищает `sell` в [`GameScene::click_trade_slot`].
    /// (D22/`589060`): лот — НАСТОЯЩИЙ экземпляр предмета ([`CounterLot`]) плюс номер выложившего тела: при закрытии непроданное возвращается исходному владельцу,
    /// а не «нынешнему выделенному бойцу», поэтому владелец запоминается в момент выкладывания и переживает смену героя.
    pub(in crate::level::scene) counter: Vec<CounterLot>,
    /// Выделенный предмет в отфильтрованном списке ТЕКУЩЕЙ вкладки: `up_buy`/`down_buy` листают, `buy` читает. Зажимается там, где читается, потому что `buy` меняет длину списка.
    pub(in crate::level::scene) selected: usize,
    /// С КАКИМ торговцем идёт торговля — тем, к телу которого кликнули и к которому подошёл боец.
    /// У оригинала поля нет: `sub_572110` (`0x572110`) получает торговца АРГУМЕНТОМ (`TraderEntity::Accept`, `0x5AFC70`, слот 2) и передаёт в `sub_550E90` (`0x550E90`);
    /// у порта данные экрана живут в `GameScene`, поэтому аргумент хранится здесь. Заполняет [`GameScene::open_trade_with`], обнуляет [`GameScene::open_screen`] на другом экране.
    pub(in crate::level::scene) with: Option<usize>,
    /// Прилавок, отложенный до конца разговора. У оригинала вопрос выдачи «Вы желаете отдать предметы?» модален внутри обхода подписчиков `on_talk` (`sub_629330` → `sub_550A90`),
    /// поэтому шаг 2 визитора торговца `sub_572110` (гейт `sub_5C2060`) видит его ИСХОД: на «да» очередь несёт акты `on success`, экран не открывается, реплика играется ДО прилавка.
    /// Порт поднимает вопрос кадрами позже ([`crate::logic::pol::runtime::PolRuntime::pump_bring_deliveries`]): визитор ставит торговца сюда, экран открывает [`GameScene::pump_campaign`] после разговора.
    /// Сбрасывается открытием экрана ([`GameScene::open_trade_with`]) и новым визитором.
    pub(in crate::level::scene) pending: Option<usize>,
}

impl TradeUi {
    /// Запоминает [`Self::slot_table`] — `TradeSlots.txt`, та же дисциплина «грузить раз», что [`InventoryUi::ensure_slot_table`] у `InventorySlots.txt` (половина `dword_7111F0` конструктора `ShopFormImp`).
    /// Возвращает строку диагностики при отказе загрузки (в ленту её кладёт [`GameScene::tech_note`]).
    pub(in crate::level::scene) fn ensure_slot_table(&mut self, assets: &Assets) -> Option<String> {
        if self.slot_table.is_some() {
            return None;
        }
        match crate::logic::slots::SlotTable::load(assets, "TradeSlots") {
            Ok(table) => {
                self.slot_table = Some(table);
                None
            }
            Err(error) => Some(format!("TradeSlots.txt не загрузился: {error}")),
        }
    }

    /// Запоминает [`Self::trader_table`] — `Scripts/Logic/traders.txt`, читается раз по той же причине, что [`Self::ensure_slot_table`]: `buy`/`sell` ([`GameScene::trade_buy`]/[`GameScene::trade_sell`]) на каждом клике нужны [`crate::logic::trade::TraderInfo::trades`] и его карта факторов, а не сырой текст `traders.txt`.
    /// Возвращает строку диагностики при отказе загрузки.
    pub(in crate::level::scene) fn ensure_trader_table(
        &mut self,
        assets: &Assets,
    ) -> Option<String> {
        if self.trader_table.is_some() {
            return None;
        }
        match crate::logic::trade::TraderTable::load(assets) {
            Ok(table) => {
                self.trader_table = Some(table);
                None
            }
            Err(error) => Some(format!("traders.txt не загрузился: {error}")),
        }
    }

    /// Колонка торговца `traders.txt` по `sys_name` тела партнёра ([`GameScene::trade_partner_info`] находит тело). `None` до [`Self::ensure_trader_table`] или у торговца, которого нет в таблице.
    #[must_use]
    pub(in crate::level::scene) fn trader_info(
        &self,
        sys_name: &str,
    ) -> Option<&crate::logic::trade::TraderInfo> {
        self.trader_table.as_ref()?.get(sys_name)
    }

    /// Собственная сетка слотов `TradeScreen` — в ДВА прохода [`crate::logic::slot_view::SlotLayout::build`]: функция берёт ровно ОДИН срез `ground` на все привязки с `strategy.group == None`, а в [`crate::logic::slots::TRADE_SLOT_BINDINGS`] таких строк ДВЕ (`S_TRADE`, `S_GROUND`), у [`crate::logic::slots::INVENTORY_SLOT_BINDINGS`] была одна. Сделано здесь, швом над публичным API `slot_view`, а не в модуле — тот закончен и доказан.
    /// Проход один — `S_TRADE` отдельно, `ground` = [`Self::counter`]; проход два — все остальные строки (`S_GROUND` … `S_HEAD`), `ground` = `ground` ВЫБРАННОГО тела ([`InventoryUi::ground_items`]), как у [`GameScene::inventory_layout`]. Векторы `groups` склеиваются в порядке [`crate::logic::slots::TRADE_SLOT_BINDINGS`] (`0` — `S_TRADE`, `1` — `S_GROUND`, `2..9` — семь карманов), и [`crate::logic::slot_view::SlotItem::group`] каждого предмета переписывается: `build` второго прохода нумерует группы `0..8` (не зная, что это не весь экран), и без правки поле читалось бы на единицу меньше. Сегодня его никто не читает ([`crate::logic::slot_view::SlotLayout::hit`] сам пересчитывает индекс группы обходом `groups`), но неверное значение хуже того, которого просто никто пока не требует.
    /// `None` при тех же условиях, что [`GameScene::inventory_layout`]: таблица не загружена или (новое) нет торговца ([`Self::with`]); без выбранного тела вызывающий не зовёт.
    #[must_use]
    pub(in crate::level::scene) fn layout(
        &self,
        placement: &PopulationPlacement,
        ground: &[carried::Carried],
        item_tables: &ItemTables,
    ) -> Option<crate::logic::slot_view::SlotLayout> {
        let table = self.slot_table.as_ref()?;
        self.with?;
        let empty_inventory: crate::logic::death::Inventory<carried::Carried> =
            crate::logic::death::Inventory::new();
        // Обе половины строятся С ПАМЯТЬЮ. Прилавок идёт первым, поэтому его номера групп совпадают со склеенными; карманам нужна та же память, сдвинутая на длину прилавка (`CellMemory::rebased` — портовая сантехника склейки, не факт оригинала). Прилавок — лоты [`CounterLot`], раскладке нужен срез предметов: снимается покомпонентно (прилавок мал, клоны дёшевы относительно кадра).
        let counter_items: Vec<carried::Carried> =
            self.counter.iter().map(|lot| lot.item.clone()).collect();
        let counter = crate::logic::slot_view::SlotLayout::build_with_memory(
            table,
            &crate::logic::slots::TRADE_SLOT_BINDINGS[..1],
            &empty_inventory,
            &counter_items,
            item_tables,
            &self.cells,
        );
        let pockets = crate::logic::slot_view::SlotLayout::build_with_memory(
            table,
            &crate::logic::slots::TRADE_SLOT_BINDINGS[1..],
            &placement.inventory,
            ground,
            item_tables,
            &self.cells.rebased(counter.groups.len()),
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

    /// Список товаров вкладки `page` — набор категорий [`TRADE_TABS`]`[page]`, отфильтрованный по полке `stock` торговца ([`Body::stock`]). Пусто при `page`, которого `TradeScreen` сам не рождает (`>= 5`; достижимо лишь индексом страницы другого экрана, переживающим переключение, чему мешает сброс в [`GameScene::open_screen`]).
    /// Это список РАЗЛИЧНЫХ товаров вкладки: полка держит ЭКЗЕМПЛЯРЫ, строка — ТОВАР; список схлопывается по `sys_name` в порядке первого вхождения (сверка с оригиналом — в доке [`GameScene::trade_tab_stock`]). Категория экземпляра выводится [`crate::logic::trade::TradeCategory::of_carried`]. Товары без имени (`Carried::Money`, на полке не бывают) не схлопываются — у каждого свой индекс.
    #[must_use]
    pub(in crate::level::scene) fn tab_rows(stock: &[carried::Carried], page: usize) -> Vec<usize> {
        let categories = TRADE_TABS
            .get(page)
            .map_or(&[][..], |(_, categories)| *categories);
        let mut seen: Vec<&str> = Vec::new();
        let mut rows: Vec<usize> = Vec::new();
        for (index, item) in stock.iter().enumerate() {
            if !crate::logic::trade::TradeCategory::of_carried(item)
                .is_some_and(|category| categories.contains(&category))
            {
                continue;
            }
            // Первый экземпляр различного товара: цена/иконка/описание читаются с него ([`GameScene::trade_selected_item`]); остальные экземпляры того же имени в строку не превращаются — они в `quantity`.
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

    /// Подсвеченная строка вкладки — ПОЗИЦИЯ ТОВАРА, на которую указывает [`Self::selected`], зажатая длиной списка `rows` ([`Self::tab_rows`]), а не удерживаемая в диапазоне на каждой записи: список сжимается из-под индекса только когда `buy` забирает ПОСЛЕДНИЙ экземпляр товара. `None` на пустой вкладке.
    #[must_use]
    pub(in crate::level::scene) fn selected_row(&self, rows: &[usize]) -> Option<usize> {
        let len = rows.len();
        if len == 0 {
            return None;
        }
        rows.get(self.selected.min(len - 1)).copied()
    }

    /// Зачислить `amount` в кошелёк отряда (насыщающее сложение). Возвращает сумму ДО зачисления — для строк диагностики вызывающего.
    pub(in crate::level::scene) fn deposit(&mut self, amount: i32) -> i32 {
        let before = self.purse.amount();
        self.purse.set(before.saturating_add(amount));
        before
    }

    /// Прилавок лежит внутри записи и исчез вместе с ней, а номер партнёра остался бы — открытый экран показывал бы товар нового жильца. `pending` НЕ чистится.
    pub(in crate::level::scene) fn forget(&mut self, number: usize) {
        if self.with == Some(number) {
            self.with = None;
        }
    }
}
