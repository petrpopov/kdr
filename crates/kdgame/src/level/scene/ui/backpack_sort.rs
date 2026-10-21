//! Интерфейс: YOLO-укладка рюкзака — автосортировка при подборе с земли и от торговца, покупка сразу в рюкзак, уплотнение клавишей ({ОТСТ решение владельца}). Сама укладка — [`crate::logic::backpack_pack`].

use crate::core::config::{YOLO_AUTO_SORT_KEY, YOLO_BUY_TO_BACKPACK_KEY, YOLO_SORT_HOTKEY_KEY};
use crate::level::scene::tactical::yolo_on;
use crate::level::scene::*;
use crate::logic::death::Group;
use crate::logic::slots::{SlotDef, INVENTORY_SLOT_BINDINGS, TRADE_SLOT_BINDINGS};

/// Группы, которые уплотняет клавиша: карманы и рюкзак, вещи переезжают между ними.
const SORTED_POCKETS: [Group; 3] = [Group::KneeLeft, Group::KneeRight, Group::Backpack];

/// Номер строки раскладки, в которую привязка кладёт группу хранилища `group`; номер раскладки равен номеру привязки, пока каждая привязка разрешается (см. [`crate::logic::slot_view::SlotItem::group`]).
fn binding_index(
    bindings: &[(&str, u8, Option<crate::logic::slots::Decorator>)],
    group: Group,
) -> Option<usize> {
    bindings.iter().position(|&(_, id, _)| {
        crate::logic::slots::strategy_for_id(id).and_then(|strategy| strategy.group) == Some(group)
    })
}

impl GameScene {
    /// Включена ли автосортировка рюкзака.
    pub(in crate::level::scene) fn auto_sort_on() -> bool {
        yolo_on(YOLO_AUTO_SORT_KEY)
    }

    /// Геометрия группы хранилища `group` из `InventorySlots.txt` (у `TradeSlots.txt` карманы те же).
    fn pocket_def(&mut self, group: Group) -> Option<SlotDef> {
        self.ensure_inventory_slot_table();
        let table = self.inventory.slot_table.as_ref()?;
        let (name, ..) = INVENTORY_SLOT_BINDINGS[binding_index(&INVENTORY_SLOT_BINDINGS, group)?];
        table.get(name).cloned()
    }

    /// Слоты группы переписаны укладкой: память ячеек обоих экранов о ней больше ничего не значит, раскладка ляжет заново по новому порядку.
    fn forget_pocket_cells(&mut self, group: Group) {
        if let Some(index) = binding_index(&INVENTORY_SLOT_BINDINGS, group) {
            self.inventory.cells.forget_group(index);
        }
        if let Some(index) = binding_index(&TRADE_SLOT_BINDINGS, group) {
            self.trade.cells.forget_group(index);
        }
    }

    /// Уложить рюкзак тела `index` плотно вместе с `extra`. `Err(extra)` — не уложить, рюкзак не тронут.
    pub(in crate::level::scene) fn repack_backpack(
        &mut self,
        index: usize,
        extra: Option<carried::Carried>,
    ) -> Result<(), Option<carried::Carried>> {
        let Some(def) = self.pocket_def(Group::Backpack) else {
            return Err(extra);
        };
        let item_tables = &self.level.item_tables;
        let Some(placement) = Self::body_of_mut(&mut self.world.entities, index) else {
            return Err(extra);
        };
        crate::logic::backpack_pack::repack_group(
            &mut placement.inventory,
            Group::Backpack,
            &def,
            item_tables,
            extra,
        )?;
        self.forget_pocket_cells(Group::Backpack);
        Ok(())
    }

    /// Вместит ли обычная раскладка рюкзака тела `index` все его предметы — то, что проверит открытие экрана (`SlotStrategy::Fill`, не вместившееся падает на землю).
    pub(in crate::level::scene) fn backpack_lays_out(&mut self, index: usize) -> bool {
        let Some(def) = self.pocket_def(Group::Backpack) else {
            return true;
        };
        let Some(placement) = self.try_body(index) else {
            return true;
        };
        let items: Vec<carried::Carried> = placement
            .inventory
            .iter_group(Group::Backpack)
            .map(|(_, item)| item.clone())
            .collect();
        let order: Vec<usize> = (0..items.len()).collect();
        crate::logic::backpack_pack::lays_out_in_order(
            &def,
            &items,
            &order,
            &self.level.item_tables,
        )
    }

    /// Сброс с курсора в рюкзак с перекладкой (YOLO «автосортировка», предмет с земли или с прилавка): `true` — предмет уложен (или отказ показан), `false` — идти обычным путём. Мышь должна быть над рюкзаком; приём (`CanAccept`, ОД) — как у обычного сброса, место ищется перекладкой всего рюкзака, и отказ — только если не уложить никак.
    pub(in crate::level::scene) fn drop_with_repack(
        &mut self,
        layout: &crate::logic::slot_view::SlotLayout,
        index: usize,
        held: &crate::logic::slot_drag::Held,
        (x, y): (i32, i32),
    ) -> bool {
        use crate::logic::slot_view::SlotHit;
        let Some(group_index) = layout.hit(x, y).map(|hit| match hit {
            SlotHit::Item { group, .. } | SlotHit::Cell { group, .. } => group,
        }) else {
            return false;
        };
        let into_backpack = layout
            .groups
            .get(group_index)
            .is_some_and(|view| view.strategy.group == Some(Group::Backpack));
        if !into_backpack {
            return false;
        }
        let combat_mode = self.world.combat.current;
        let pick_up_mps_per_kg = self.level.unit_inv_extra().pick_up_mps_per_kg;
        let Some(placement) = self.try_body(index) else {
            return false;
        };
        let taker = crate::logic::slots::Taker {
            move_points: placement.current_mp.unwrap_or(0),
            wisdom: placement.wisdom + placement.wisdom_bonus,
            strength: placement.effective_strength(),
            can_use_scuba: self.can_use_scuba_of(index),
            pick_up_mps_per_kg,
        };
        // Отказ приёма (сила, ум, ОД) — тот же, что дал бы обычный сброс: пусть его и покажет обычный путь.
        let Ok(mp_spent) = crate::logic::slot_drag::acceptance(
            layout,
            held,
            group_index,
            &self.level.item_tables,
            &taker,
            combat_mode,
        ) else {
            return false;
        };
        if self
            .repack_backpack(index, Some(held.item.clone()))
            .is_err()
        {
            return false;
        }
        self.spend_drop_mp_yolo(index, mp_spent);
        let placed = crate::logic::slot_drag::DropOutcome::Placed {
            slot: 0,
            group: group_index,
            cell: crate::logic::slots::Placed { x: 0, y: 0 },
            mp_spent,
        };
        if let Some(variant) =
            crate::logic::logic_sounds::drop_cue(&self.voices.logic_sounds, layout, &placed)
                .map(str::to_owned)
        {
            self.audio
                .sound
                .play_ui_oneshot(sound::GROUP_LOGIC_2D, &variant);
        }
        self.inventory.held = None;
        self.tech_note(format!(
            "рюкзак уложен заново вместе с {} (-{mp_spent} ОЗ)",
            held.icon
        ));
        true
    }

    /// Списать цену сброса так же, как обычный сброс (вне боя не списывается).
    fn spend_drop_mp_yolo(&mut self, index: usize, mp_spent: i32) {
        let combat_mode = self.world.combat.current;
        if let Some(placement) = Self::body_of_mut(&mut self.world.entities, index) {
            placement.current_mp = placement
                .current_mp
                .map(|mp| crate::logic::movepoints::spend_mp(mp, mp_spent, combat_mode));
        }
    }

    /// YOLO «покупка сразу в рюкзак»: положить купленное покупателю `buyer`. `Err(item)` — галка снята, приём отказал или места нет: вещь идёт на прилавок, как у оригинала.
    pub(in crate::level::scene) fn buy_into_backpack(
        &mut self,
        buyer: usize,
        item: carried::Carried,
    ) -> Result<(), carried::Carried> {
        if !yolo_on(YOLO_BUY_TO_BACKPACK_KEY) {
            return Err(item);
        }
        let Some(facts) = crate::logic::slots::facts_for(&item, &self.level.item_tables) else {
            return Err(item);
        };
        let pick_up_mps_per_kg = self.level.unit_inv_extra().pick_up_mps_per_kg;
        let combat_mode = self.world.combat.current;
        let Some(placement) = self.try_body(buyer) else {
            return Err(item);
        };
        let taker = crate::logic::slots::Taker {
            move_points: placement.current_mp.unwrap_or(0),
            wisdom: placement.wisdom + placement.wisdom_bonus,
            strength: placement.effective_strength(),
            can_use_scuba: self.can_use_scuba_of(buyer),
            pick_up_mps_per_kg,
        };
        // Как перенос с прилавка в рюкзак: источник не земля.
        let refusal = crate::logic::slots::can_take(
            crate::logic::slots::Source::Held,
            &taker,
            &facts,
            Group::Backpack.code(),
            false,
            combat_mode,
        );
        if !refusal.allowed() {
            return Err(item);
        }
        if Self::auto_sort_on() {
            return self
                .repack_backpack(buyer, Some(item.clone()))
                .map_err(|_| item);
        }
        self.place_in_free_backpack_cell(buyer, item)
    }

    /// Положить предмет в первое свободное место рюкзака текущей раскладки торговли (без перекладки) и запомнить ячейку.
    fn place_in_free_backpack_cell(
        &mut self,
        buyer: usize,
        item: carried::Carried,
    ) -> Result<(), carried::Carried> {
        let Some(footprint) = crate::logic::slots::footprint(&item, &self.level.item_tables) else {
            return Err(item);
        };
        let Some(layout) = self.trade_layout() else {
            return Err(item);
        };
        let Some(group_index) = layout
            .groups
            .iter()
            .position(|view| view.strategy.group == Some(Group::Backpack))
        else {
            return Err(item);
        };
        let mut probe = layout.groups[group_index].grid.clone();
        let Some(cell) = probe.place(footprint.0, footprint.1) else {
            return Err(item);
        };
        let Some(placement) = self.try_body_mut(buyer) else {
            return Err(item);
        };
        let Ok(slot) = placement.inventory.insert(Group::Backpack, item.clone()) else {
            return Err(item);
        };
        self.trade.cells.pin_all(&layout);
        self.trade.cells.remember(group_index, slot, cell);
        Ok(())
    }

    /// YOLO «сортировка клавишей» (Ctrl/Cmd+S): при открытом инвентаре разложить заново рюкзак и карманы ВЫБРАННОГО бойца: обоймы склеиваются, в карманы — нужное под рукой, остальное плотно в рюкзак ([`crate::logic::backpack_pack::repack_with_pockets`]). Без галки, без открытого инвентаря или без выбора клавиша ничего не делает.
    pub(in crate::level::scene) fn sort_inventory_hotkey(&mut self) {
        if !yolo_on(YOLO_SORT_HOTKEY_KEY) {
            return;
        }
        if self.ui.screens.current() != crate::logic::screens::GameScreenState::Inventory {
            return;
        }
        let Some(index) = self.world.selected else {
            return;
        };
        let mut defs: Vec<(Group, SlotDef)> = Vec::new();
        for group in SORTED_POCKETS {
            let Some(def) = self.pocket_def(group) else {
                return;
            };
            defs.push((group, def));
        }
        let pockets: Vec<(Group, &SlotDef)> = defs
            .iter()
            .filter(|(group, _)| *group != Group::Backpack)
            .map(|(group, def)| (*group, def))
            .collect();
        let Some((_, backpack)) = defs.iter().find(|(group, _)| *group == Group::Backpack) else {
            return;
        };
        let item_tables = &self.level.item_tables;
        let Some(placement) = Self::body_of_mut(&mut self.world.entities, index) else {
            return;
        };
        let done = crate::logic::backpack_pack::repack_with_pockets(
            &mut placement.inventory,
            &pockets,
            backpack,
            item_tables,
        );
        if done {
            for group in SORTED_POCKETS {
                self.forget_pocket_cells(group);
            }
            self.tech_note(format!("инвентарь тела #{index} уплотнён"));
        } else {
            self.tech_note(format!("инвентарь тела #{index}: уплотнить не удалось"));
        }
    }
}
