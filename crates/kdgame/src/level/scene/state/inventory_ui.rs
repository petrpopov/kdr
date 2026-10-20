use crate::level::scene::*;
use crate::logic::placement::PopulationPlacement;

/// Инвентарь: рука с предметом, память ячеек, таблица слотов, прибавки лвл-апа, интерес к значкам, ящик и полка трупа.
pub(in crate::level::scene) struct InventoryUi {
    /// `Scripts/interface/InventorySlots.txt`, читается один раз: оригинал держит таблицу в глобале (`dword_7111F0`), выбор `InventoryFormImp3::ctor` ([`crate::logic::slots::INVENTORY_SLOT_BINDINGS`]).
    /// `None` до первого [`Self::ensure_slot_table`] (зовёт [`GameScene::ensure_inventory_slot_table`]); навсегда `None` (с одним [`GameScene::post_message`]), если таблица не загрузилась.
    pub(in crate::level::scene) slot_table: Option<crate::logic::slots::SlotTable>,
    /// Предмет «на курсоре» — состояние `DragDropManager`, а не поле тела: отпускания кнопки у оригинала нет, только клик-взял/клик-положил через ОДИН общий курсор игрока.
    /// Клик СНИМАЕТ предмет с экрана либо кладёт снятый ранее; отдельного «выделения» нет. `None` — курсор пуст.
    pub(in crate::level::scene) held: Option<crate::logic::slot_drag::Held>,
    /// Где лежат предметы `InventoryScreen`, пока экран открыт: [`crate::logic::slot_view::CellMemory`] — объект вида оригинала ({ДИЗ} `0x48436C–0x48437C`).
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

impl InventoryUi {
    /// Запоминает [`Self::slot_table`]: читается один раз и держится до конца уровня — роль `dword_7111F0` оригинала (`InventoryFormImp3::ctor` и `ShopFormImp::ctor` читают ОДИН глобал, а не перепарсивают файл при каждом открытии экрана).
    /// Возвращает строку диагностики при отказе загрузки (её кладёт в ленту [`GameScene::tech_note`], не этот метод).
    pub(in crate::level::scene) fn ensure_slot_table(&mut self, assets: &Assets) -> Option<String> {
        load_slot_table_once(&mut self.slot_table, assets, "InventorySlots")
    }

    /// Собственная сетка слотов `InventoryScreen` для ВЫБРАННОГО тела: [`crate::logic::slot_view::SlotLayout::build`] над [`Self::slot_table`], [`crate::logic::slots::INVENTORY_SLOT_BINDINGS`], [`crate::logic::death::Inventory`] тела `placement` и полкой `ground` для `S_GROUND` ([`Self::ground_items`]). `None` до первого [`Self::ensure_slot_table`] (её надо звать первой — метод не зовёт нарочно: он берёт `&self`).
    #[must_use]
    pub(in crate::level::scene) fn layout(
        &self,
        placement: &PopulationPlacement,
        ground: &[carried::Carried],
        item_tables: &ItemTables,
    ) -> Option<crate::logic::slot_view::SlotLayout> {
        let table = self.slot_table.as_ref()?;
        // С памятью ячеек: иначе каждый кадр раскладывал бы заново first-fit'ом.
        Some(crate::logic::slot_view::SlotLayout::build_with_memory(
            table,
            &crate::logic::slots::INVENTORY_SLOT_BINDINGS,
            &placement.inventory,
            ground,
            item_tables,
            &self.cells,
        ))
    }

    /// Источник `S_GROUND`: что нашёл бы [`GameScene::pick_up_from_ground`] под бойцом по тому же правилу — предметы в радиусе 2.0 мировых единицы от центра гекса бойца (`UsualGround`/`sub_569660`+`sub_53BC50`+`sub_546BE0`), не только гекс под ногами. ⚠️ Не ВСЁ, что показал бы настоящий `S_GROUND`: прилавок `S_TRADE` рынка — отдельный источник (строка `None`-группы в [`crate::logic::slots::TRADE_SLOT_BINDINGS`]); и реестр дропа читается заново на каждый вызов — дёшево (реестр дропа уровня — десятки записей).
    /// `standing_center` — центр гекса бойца ([`Self::standing_hex_center`]); зовётся лениво, только когда полка пола, а не ящика/трупа.
    #[must_use]
    pub(in crate::level::scene) fn ground_items(
        &self,
        drops: &crate::logic::death::WorldDrops<carried::Carried>,
        standing_center: impl FnOnce() -> [f32; 3],
    ) -> Vec<carried::Carried> {
        // Пока открыто ОКНО контейнера, нижняя полка — ПОЛКА ЯЩИКА (`StoreBoxGround2` вместо `UsualGround`, `sub_5729A0` → `sub_550850`), а не пол под ногами. Остаток ([`Self::storebox`]) живёт дольше экрана.
        if self.storebox_open {
            if let Some(state) = &self.storebox {
                return state.items.clone();
            }
        }
        self.ground_entries(drops, standing_center)
            .into_iter()
            .map(|(_, item)| item)
            .collect()
    }

    /// Фильтр [`Self::ground_items`] с индексом записи [`crate::logic::death::WorldDrops`] при каждом предмете — индекс, которого `SlotLayout::build` не видит (получает обычный `Vec`), и единственное, что нужно [`GameScene::click_inventory_slot`], чтобы реально ВЫНУТЬ предмет из реестра, а не просто показать. k-я запись здесь по построению тот же предмет, что показывает k-й слот [`Self::ground_items`]: оба идут по `drops.iter()` в том же порядке по тому же фильтру, и между двумя вызовами одного клика ([`GameScene::inventory_layout`], затем этот) реестр не меняется.
    #[must_use]
    pub(in crate::level::scene) fn ground_entries(
        &self,
        drops: &crate::logic::death::WorldDrops<carried::Carried>,
        standing_center: impl FnOnce() -> [f32; 3],
    ) -> Vec<(usize, carried::Carried)> {
        // Индексы активной полки ящика — позиции в [`Self::storebox`], не в [`WorldObjects::drops`]; [`GameScene::take_from_ground`] читает их той же веткой.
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
        // Пока открыто окно полки ТРУПА (`sub_572110` → `sub_550E90`, `UsualGround` окна центрирован на subject формы — труп, `sub_587FB0` `this+16`), нижняя полка — ЗЕМЛЯ ВОКРУГ ТРУПА. Радиус тот же предикат [`Self::within_ground_shelf_radius`] (2.0, `sub_569660` `0x40000000`), что у Z-полки: отличается только ЦЕНТР. Индексы — настоящие записи реестра.
        if let Some(shelf) = &self.corpse_shelf {
            let center = shelf.center;
            return drops
                .iter()
                .filter(|(_, ground)| Self::within_ground_shelf_radius(center, ground.position))
                .map(|(entry, ground)| (entry, ground.item.clone()))
                .collect();
        }
        let center = standing_center();
        drops
            .iter()
            .filter(|(_, ground)| Self::within_ground_shelf_radius(center, ground.position))
            .map(|(entry, ground)| (entry, ground.item.clone()))
            .collect()
    }

    /// Центр гекса бойца для полки пола: у оригинала читается из геометрической таблицы карты (`sub_546900` → гекс владельца → `sub_546BE0` берёт центр из таблицы, stride 56, поля +0/+4). Порт берёт ТАБЛИЧНЫЙ центр из своей копии `.grid` (`Hex::center`); без сетки (уровень без `.grid`, который оригинал вовсе не грузит) — формулу `hex_to_world`, корпусно совпадающую с табличными центрами. `standing` вне карты даёт формульный центр без паники на отрицательных координатах.
    pub(in crate::level::scene) fn standing_hex_center(
        grid: Option<&SealedGrid>,
        standing: (i32, i32),
    ) -> [f32; 3] {
        if let (Ok(x), Ok(y)) = (usize::try_from(standing.0), usize::try_from(standing.1)) {
            if let Some(hex) = grid.and_then(|grid| grid.hex(x, y)) {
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

    /// Предикат полки пола — «предмет в радиусе 2.0 мировых единицы от центра гекса бойца», строго (`{ДИЗ 0x546C31} comiss xmm0, xmm1; seta`: `radius² > dx²+dy²`, ровно 2.0 не проходит), в плоскости x/y. Радиус и маску классов 2047 пишет в предикат инициализация итератора `UsualGroundItor` — `sub_569660`: `push 0x7ff`, `mov dword ptr [esp], 0x40000000` (=2.0f) перед `sub_545330`; сам предикат — `ThingDetails::CircleIterateCondition` (`sub_53BC50`), позиция предмета — позиция его сценического объекта, то есть РАССЕЯННОЕ место, где модель реально лежит (`sub_5469C0`; рассеяние ±0.45 — `sub_546160`). Проверяется точный f32-квадрат, как у оригинала, без `sqrt`.
    pub(in crate::level::scene) fn within_ground_shelf_radius(
        center: [f32; 3],
        position: [f32; 3],
    ) -> bool {
        let dx = position[0] - center[0];
        let dy = position[1] - center[1];
        const GROUND_SHELF_RADIUS: f32 = 2.0;
        GROUND_SHELF_RADIUS * GROUND_SHELF_RADIUS > dx * dx + dy * dy
    }

    /// Взять `item` на курсор из ячейки `from_slot` группы `from_group` раскладки: [`crate::logic::slot_drag::Held`] с габаритом и иконкой `slot_item` и точкой хвата под курсором. Возвращает путь иконки — для строки диагностики вызывающего.
    pub(in crate::level::scene) fn lift(
        &mut self,
        item: carried::Carried,
        from_group: usize,
        from_slot: usize,
        slot_item: &crate::logic::slot_view::SlotItem,
        cursor: (i32, i32),
    ) -> String {
        let held = crate::logic::slot_drag::Held {
            item,
            from_group,
            from_slot,
            footprint: slot_item.footprint,
            icon: slot_item.icon.clone(),
            grab: (cursor.0 - slot_item.rect[0], cursor.1 - slot_item.rect[1]),
        };
        let icon = held.icon.clone();
        self.held = Some(held);
        icon
    }
}

/// Прочитать `Scripts/interface/<stem>.txt` в `slot`, если там ещё пусто (`InventorySlots`/`TradeSlots`: таблицы слотов грузятся раз за уровень). Ответ — строка диагностики при отказе.
pub(in crate::level::scene) fn load_slot_table_once(
    slot: &mut Option<crate::logic::slots::SlotTable>,
    assets: &Assets,
    stem: &str,
) -> Option<String> {
    if slot.is_some() {
        return None;
    }
    match crate::logic::slots::SlotTable::load(assets, stem) {
        Ok(table) => {
            *slot = Some(table);
            None
        }
        Err(error) => Some(format!("{stem}.txt не загрузился: {error}")),
    }
}
