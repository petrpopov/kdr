use crate::level::scene::*;

/// Инвентарь: рука с предметом, память ячеек, таблица слотов, прибавки лвл-апа, интерес к значкам, ящик и полка трупа.
pub(in crate::level::scene) struct InventoryUi {
    /// `Scripts/interface/InventorySlots.txt`, читается один раз: оригинал держит таблицу в глобале (`dword_7111F0`), выбор [`InventoryFormImp3::ctor`] ([`crate::logic::slots::INVENTORY_SLOT_BINDINGS`]).
    /// `None` до первого [`GameScene::inventory_layout`]; навсегда `None` (с одним [`GameScene::post_message`]), если таблица не загрузилась.
    pub(in crate::level::scene) slot_table: Option<crate::logic::slots::SlotTable>,
    /// Предмет «на курсоре» — состояние `DragDropManager`, а не поле тела: отпускания кнопки у оригинала нет, только клик-взял/клик-положил через ОДИН общий курсор игрока.
    /// Клик СНИМАЕТ предмет с экрана либо кладёт снятый ранее; отдельного «выделения» нет. `None` — курсор пуст.
    pub(in crate::level::scene) held: Option<crate::logic::slot_drag::Held>,
    /// Где лежат предметы `InventoryScreen`, пока экран открыт: [`crate::logic::slot_view::CellMemory`] — объект вида оригинала ([ДИЗ] `0x48436C–0x48437C`).
    /// Без него раскладка first-fit пересобиралась каждый кадр и предмет уезжал из ячейки игрока. Обнуляется в [`GameScene::open_screen`] — `SlotStrategy::Fill` (`sub_5B2190`).
    pub(in crate::level::scene) cells: crate::logic::slot_view::CellMemory,
    /// Восемь временных прибавок `StandartLeveluper` (`this+12..this+40`) в порядке [`crate::logic::levelup`]: сила, ловкость, реакция, точность, интеллект, механика, зрение, HP.
    /// Плюс/минус (`sub_58A310`/`sub_589AF0` через [`GameScene::handle_screen_widget`]) пишут только их; тело и `free_points` не тронуты до применения
    /// (`sub_589840`, [`GameScene::leveluper_commit`]) при закрытии листа или смене героя (`sub_58AA00`). Деструктор (`sub_5897B0`) коммит не вызывает.
    pub(in crate::level::scene) leveluper_temps: [i32; crate::logic::levelup::TRAIT_COUNT],
    /// Над каким предметом висит курсор и как давно ([`crate::logic::slot_view::IconInterest`]): вход подсветки «патрон подходит стволу».
    /// Одно поле на оба экрана: открытый экран забирает кадр целиком ([`GameScene::interface_overlay`]); гасится в [`GameScene::open_screen`] вместе с ячейками.
    pub(in crate::level::scene) icon_interest: crate::logic::slot_view::IconInterest,
    /// Активное окно-хранилище контейнера (`StoreBoxGround2`), см. [`StoreBoxState`].
    pub(in crate::level::scene) storebox: Option<StoreBoxState>,
    /// Показано ли СЕЙЧАС окно-хранилище (полка ящика в листе персонажа). Открыватель `sub_550850` получает `StoreBoxGround2` АРГУМЕНТОМ:
    /// обычный инвентарь по `I` полку не показывает, даже пока [`Self::storebox`] жив; закрытие экрана гасит флаг, но не остаток.
    pub(in crate::level::scene) storebox_open: bool,
    /// Активное окно полки трупа (аналог `UsualGround`): пока открыто, `S_GROUND` показывает землю вокруг ТРУПА, а не выделенного бойца ([`GameScene::open_corpse_shelf`]).
    pub(in crate::level::scene) corpse_shelf: Option<CorpseShelf>,
}
