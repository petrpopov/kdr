//! Интерфейс: раскладка инвентаря, земли и торговли. Сама раскладка живёт на [`InventoryUi`]/[`TradeUi`]; здесь — тонкие методы сцены, подставляющие им тело, землю и таблицы.

use crate::level::scene::*;
use crate::logic::placement::PopulationPlacement;

impl GameScene {
    /// См. [`InventoryUi::ensure_slot_table`]; диагностику отказа кладёт в ленту здесь.
    pub(in crate::level::scene) fn ensure_inventory_slot_table(&mut self) {
        if let Some(note) = self.inventory.ensure_slot_table(&self.level.assets) {
            // Отказ загрузки ресурса — диагностика, в ленту не идёт.
            self.tech_note(note);
        }
    }

    /// См. [`InventoryUi::layout`]: раскладка `InventoryScreen` ВЫБРАННОГО тела над [`Self::ground_under`]. `None` без выбора или до первого [`Self::ensure_inventory_slot_table`].
    #[must_use]
    pub(in crate::level::scene) fn inventory_layout(
        &self,
    ) -> Option<crate::logic::slot_view::SlotLayout> {
        self.inventory.slot_table.as_ref()?;
        let selected = self.world.selected?;
        let placement = self.try_body(selected)?;
        let ground = self.ground_under(placement);
        let mut layout = self
            .inventory
            .layout(placement, &ground, &self.level.item_tables)?;
        layout.scroll_ground(self.inventory.ground_scroll.for_body(selected));
        Some(layout)
    }

    /// `SlotStrategy::Fill` (`sub_5B2190`, {ДИЗ 0x5B2190}), хвост цикла: предмет группы хозяина, которому в сетке не нашлось места (`sub_484100` вернул 0), НЕ остаётся невидимым — его вынимают из хранилища (`sub_51F670`) и отдают миру у хозяина (`sub_53DD60(sub_537BD0(), sub_546900(позиция хозяина), предмет)`): он падает на землю. Зовётся при ОТКРЫТИИ экрана. Правило общее для Human/Body/Implant (слот 3 у них один адрес `5B2190`); `Hands` (`5B2140`) не читан — не трогается ({ВЫВ}). ⚠️ Ветка `sub_5172E0(entity+4(0x80000), id)` («уже подходит по маске — место не проверять») не расшифрована и не воспроизводится.
    pub(in crate::level::scene) fn spill_unfitting_to_ground(&mut self, trade: bool) {
        use crate::logic::slots::StrategyKind;
        let Some(index) = self.world.selected else {
            return;
        };
        let layout = if trade {
            self.trade_layout()
        } else {
            self.inventory_layout()
        };
        let Some(layout) = layout else {
            return;
        };
        let mut slots: Vec<usize> = Vec::new();
        for view in &layout.groups {
            let fills = matches!(
                view.strategy.kind,
                StrategyKind::Human | StrategyKind::Body | StrategyKind::Implant
            );
            if fills && view.strategy.group.is_some() {
                slots.extend(view.overflow.iter().copied());
            }
        }
        if slots.is_empty() {
            return;
        }
        let Some(position) = self
            .try_body(index)
            .map(|placement| self.standing_center_of(placement))
        else {
            return;
        };
        for slot in slots {
            let Some(item) = self
                .try_body_mut(index)
                .and_then(|placement| placement.inventory.take(slot))
            else {
                continue;
            };
            let icon = crate::logic::slot_view::icon_path(&item, &self.level.item_tables)
                .unwrap_or_default();
            self.objects.drops.add(item, position);
            self.tech_note(format!("не влезло в сетку, упало на землю: {icon}"));
        }
    }

    /// См. [`InventoryUi::ground_items`] — источник `S_GROUND` под бойцом `placement`.
    #[must_use]
    pub(in crate::level::scene) fn ground_under(
        &self,
        placement: &PopulationPlacement,
    ) -> Vec<carried::Carried> {
        self.inventory
            .ground_items(&self.objects.drops, || self.standing_center_of(placement))
    }

    /// См. [`InventoryUi::ground_entries`] — те же предметы с индексом записи реестра дропа.
    #[must_use]
    pub(in crate::level::scene) fn ground_entries_under(
        &self,
        placement: &PopulationPlacement,
    ) -> Vec<(usize, carried::Carried)> {
        self.inventory
            .ground_entries(&self.objects.drops, || self.standing_center_of(placement))
    }

    /// Центр гекса, на котором стоит `placement` ([`InventoryUi::standing_hex_center`] над сеткой мира).
    fn standing_center_of(&self, placement: &PopulationPlacement) -> [f32; 3] {
        let standing =
            crate::logic::hex::world_to_hex_coords(placement.position[0], placement.position[1]);
        InventoryUi::standing_hex_center(self.world.sealed_grid.as_ref(), standing)
    }

    /// См. [`TradeUi::ensure_slot_table`]; диагностику отказа кладёт в ленту здесь.
    pub(in crate::level::scene) fn ensure_trade_slot_table(&mut self) {
        if let Some(note) = self.trade.ensure_slot_table(&self.level.assets) {
            // Отказ загрузки ресурса — диагностика, в ленту не идёт.
            self.tech_note(note);
        }
    }

    /// См. [`TradeUi::ensure_trader_table`]; диагностику отказа кладёт в ленту здесь.
    pub(in crate::level::scene) fn ensure_trader_table(&mut self) {
        if let Some(note) = self.trade.ensure_trader_table(&self.level.assets) {
            // Отказ загрузки ресурса — диагностика, в ленту не идёт.
            self.tech_note(note);
        }
    }

    /// С каким торговцем `TradeScreen` торгует — тот, к которому подошёл боец. Закрывает прежнее решение порта (`trader_stock.keys().next()` — первый посаженный торговец уровня, пометка «решение порта, не реверс»: путь клика к `ShopFormImp::ctor` считался непрослеживаемым). Он прослеживается: у `sub_550E90` (`0x550E90`, открыватель экрана) во всём образе РОВНО ОДИН вызывающий — `sub_572110` (`0x572110`), визитор торговца, вызванный `TraderEntity::Accept` (`0x5AFC70`, слот 2) на КОНКРЕТНОЙ сущности: торговец — аргумент, и порт его носит ([`TradeUi::with`]). `None`, пока ни к одному торговцу не подошли: на уровне без торговцев, до первого клика и сразу после закрытия экрана.
    #[must_use]
    pub(in crate::level::scene) fn trade_partner(&self) -> Option<usize> {
        self.trade.with
    }

    /// [`crate::logic::trade::TraderInfo`] партнёра [`Self::trade_partner`] — колонка торговца, нужная [`crate::logic::trade::buy_price`]/`sell_price`/`buy`/`sell_all`; ищется по `sys_name` тела ([`PopulationPlacement::sys_name`], у [`Section::Traders`] это и есть заголовок колонки `traders.txt`, [`spawn_runtime`]: `PlacedCharacter::person`). `None` до [`Self::ensure_trader_table`], без торговца на уровне или (на шипнутых данных не встречалось) у торговца с `people`, которого нет в таблице.
    #[must_use]
    pub(in crate::level::scene) fn trade_partner_info(
        &self,
    ) -> Option<&crate::logic::trade::TraderInfo> {
        let index = self.trade_partner()?;
        let sys_name = &self.try_body(index)?.sys_name;
        self.trade.trader_info(sys_name)
    }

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

    /// См. [`TradeUi::layout`] — раскладка `TradeScreen` для ВЫБРАННОГО тела; `None` без таблицы, торговца или выбора.
    #[must_use]
    pub(in crate::level::scene) fn trade_layout(
        &self,
    ) -> Option<crate::logic::slot_view::SlotLayout> {
        self.trade.slot_table.as_ref()?;
        self.trade_partner()?;
        let selected = self.world.selected?;
        let placement = self.try_body(selected)?;
        let ground = self.ground_under(placement);
        let mut layout = self
            .trade
            .layout(placement, &ground, &self.level.item_tables)?;
        layout.scroll_ground(self.trade.ground_scroll.for_body(selected));
        Some(layout)
    }

    /// Список товаров ТЕКУЩЕЙ вкладки — [`TradeUi::tab_rows`] над полкой партнёра [`Self::trade_partner`] и страницей [`UiRoot::screen_page`]. Пусто без торговца или без товара.
    /// Это список РАЗЛИЧНЫХ товаров вкладки. Полка держит ЭКЗЕМПЛЯРЫ ([`Body::stock`]), но строка списка покупки — ТОВАР, не экземпляр: список схлопывается по `sys_name` в порядке первого вхождения — один индекс (первый экземпляр) на различный товар. Сверка с оригиналом (кэш `$KDR_RECON_DIR/kdgame`): список покупки — `std::map` с компаратором `sub_513BF0` → `sub_536350` (тип, `sys_name`, дискриминатор), листание слотов 1/3/4 (`sub_588200`/`5883C0`/`5886C0`) ходит `lower_bound`/`upper_bound` по нему — то есть по РАЗЛИЧНЫМ записям, а `quantity` — счётчик экземпляров, не строк (виджет и не прыгает при покупке). Категория экземпляра выводится [`crate::logic::trade::TradeCategory::of_carried`]. Товары без имени (`Carried::Money`, на полке не бывают) не схлопываются — у каждого свой индекс.
    #[must_use]
    pub(in crate::level::scene) fn trade_tab_stock(&self) -> Vec<usize> {
        let Some(trader) = self.trade_partner() else {
            return Vec::new();
        };
        let Some(stock) = self.body_stock(trader) else {
            return Vec::new();
        };
        TradeUi::tab_rows(stock, self.ui.screen_page)
    }

    /// Подсвеченная строка вкладки ([`TradeUi::selected_row`] над [`Self::trade_tab_stock`]). `None` на пустой вкладке.
    #[must_use]
    pub(in crate::level::scene) fn trade_selected_index(&self) -> Option<usize> {
        self.trade.selected_row(&self.trade_tab_stock())
    }

    /// НАСТОЯЩИЙ экземпляр под выделением списка покупки: цена (`cost`/`buy_price`) и сама покупка обязаны читать один и тот же предмет (`sub_5888C0` считает цену на вещи, которую потом и передаёт игроку). Строка — различный товар (см. [`TradeUi::tab_rows`]); здесь это ПЕРВЫЙ экземпляр этого `sys_name` на полке. Цена по имени у всех экземпляров одна, так что цена строки корректна, пока `quantity > 0`.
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
