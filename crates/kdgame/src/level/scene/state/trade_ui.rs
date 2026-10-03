use crate::level::scene::*;

/// Торговля: память ячеек, таблицы слотов и торговца, прилавок, выбор, партнёр, ожидание и кошелёк.
pub(in crate::level::scene) struct TradeUi {
    /// То же для `TradeScreen`. Отдельно от [`InventoryUi::cells`]: индексы групп свои ([`crate::logic::slots::INVENTORY_SLOT_BINDINGS`] против [`crate::logic::slots::TRADE_SLOT_BINDINGS`]).
    pub(in crate::level::scene) cells: crate::logic::slot_view::CellMemory,
    /// `dword_70FBAC` — кошелёк отряда ([`crate::logic::trade::Purse`]); деньги сквозь `Take` (`sub_52C360`) — первый путь, который их зачисляет.
    pub(in crate::level::scene) purse: crate::logic::trade::Purse,
    /// `Scripts/interface/TradeSlots.txt`, читается лениво один раз, как [`InventoryUi::slot_table`] (`dword_7111F0` служит и `InventoryFormImp3::ctor`, и `ShopFormImp::ctor`).
    pub(in crate::level::scene) slot_table: Option<crate::logic::slots::SlotTable>,
    /// `Scripts/Logic/traders.txt`, лениво один раз, как [`GameScene::trade_slot_table`]. Не тянется из [`load_population`] вместе с [`GameScene::item_tables`] (тот же файл, `PeopleTables::traders`):
    /// `people` там давно вышел из области видимости, а второе чтение маленького файла дешевле переделки владения.
    pub(in crate::level::scene) trader_table: Option<crate::logic::trade::TraderTable>,
    /// Содержимое `S_TRADE` — предметы, выложенные игроком на продажу в этой сессии. Это область ПРОДАЖИ, не склад торговца ([`crate::logic::slots::TRADE_SLOT_BINDINGS`]):
    /// за декоратором `S_TRADE` (`MarketSlotDecorator`) нет `Inventory`, как и за землёй (`S_GROUND`, [`GameScene::world_drops`]); очищает `sell` в [`GameScene::click_trade_slot`].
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
