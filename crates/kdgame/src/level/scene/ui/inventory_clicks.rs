//! Интерфейс: клики по слотам инвентаря и торговли, взятие с земли и из ящиков.

use crate::level::scene::*;

impl GameScene {
    /// Клик ЛКМ по слоту инвентаря — «клик взял, клик положил» (доказано дизассемблером; отпускания кнопки у оригинала нет вовсе). Пусто на курсоре → [`crate::logic::slot_drag::take`]; непусто → [`crate::logic::slot_drag::drop_into`]. Земля (`S_GROUND`) — особый случай ОБЕИХ веток: за ней нет собственного [`crate::logic::death::Inventory`], только [`WorldObjects::drops`], пересобираемый в [`Self::ground_under`] каждый кадр; [`crate::logic::slot_drag`] структурно не может этим владеть и правильно не пытается (см. [`crate::logic::slot_drag::DropOutcome::NoStorage`]).
    /// ОТСТУПЛЕНИЕ: `can_use_scuba` недоступен — тот же пробел, что у [`Self::pick_up_from_ground`] (`people.txt::can_use_scuba` не снят ни на одном поле [`PopulationPlacement`](crate::logic::placement::PopulationPlacement)). Передаётся `false`, и здесь это РЕАЛЬНАЯ неточность (подъём с земли эту ветку никогда не бьёт): при дропе скафандра в `S_BODY` [`crate::logic::slots::Refusal::Scuba`] может отказать бойцу, который на самом деле обучен его носить.
    pub(in crate::level::scene) fn click_inventory_slot(&mut self, x: i32, y: i32) {
        let Some(index) = self.world.selected else {
            return;
        };
        let Some(layout) = self.inventory_layout() else {
            return;
        };

        match self.inventory.held.take() {
            None => self.pick_up_inventory_slot(&layout, index, (x, y)),
            Some(held) => self.drop_held_into_inventory(&layout, index, held, (x, y)),
        }
    }

    /// Клик по слоту инвентаря с пустым курсором: взять с земли или из слота.
    fn pick_up_inventory_slot(
        &mut self,
        layout: &crate::logic::slot_view::SlotLayout,
        index: usize,
        (x, y): (i32, i32),
    ) {
        use crate::logic::slot_drag::{self, TakeOutcome};
        use crate::logic::slot_view::SlotHit;

        // Взять: `sub_5B0FB0`. Предиката отказа нет: оригинал спрашивает `CanAccept` только у `Drop`.
        let Some(hit) = layout.hit(x, y) else {
            return;
        };
        let SlotHit::Item { group, item } = hit else {
            return;
        };
        let is_ground = layout
            .groups
            .get(group)
            .is_some_and(|view| view.strategy.group.is_none());
        if is_ground {
            self.take_from_ground(layout, index, group, item, (x, y));
            return;
        }
        // YOLO «извлечение имплантов»: у оригинала установленный имплант не вынимается никогда ([`slot_drag::take`]); при включённой опции клик спрашивает «да/нет». Опция выключена — путь прежний.
        if self.try_ask_implant_extraction(layout, index, (x, y), false) {
            return;
        }
        // Слот, из которого предмет вот-вот уйдёт: его ячейку помнить будет нечему, иначе следующий предмет в этом слоте унаследовал бы чужое место. Считается ДО взятия, пока раскладка описывает нынешнее состояние.
        let source_slot = layout
            .groups
            .get(group)
            .and_then(|view| view.items.get(item))
            .map(|slot_item| slot_item.inventory_slot);
        let Some(placement) = self.try_body_mut(index) else {
            return;
        };
        let outcome = slot_drag::take(layout, hit, &mut placement.inventory, (x, y));
        // ≙ `UsualSoundDecorator::Take` `sub_5B10B0` (из `SEController::slot2` `sub_5B26D0`, `0x48584C`): звук пары «взять» СТРАТЕГИИ ИСТОЧНИКА, только при успехе внутреннего `Take` (`slot5 == 0` → перепрыгнуть, `{ДИЗ 0x5B10C5..0x5B10CB}`).
        if let Some(def) = layout.groups.get(group).map(|view| view.strategy) {
            self.play_take_cue(def, &outcome);
        }
        if !matches!(outcome, TakeOutcome::Nothing) {
            if let Some(slot) = source_slot {
                self.inventory.cells.forget(group, slot);
            }
        }
        match outcome {
            TakeOutcome::Took(held) => {
                let icon = held.icon.clone();
                self.inventory.held = Some(held);
                // «на курсоре: {icon}» показывает ПУТЬ К РЕСУРСУ — добавка порта (живого отправителя в ленту у оригинала нет); диагностика, только stderr.
                self.tech_note(format!("на курсоре: {icon}"));
            }
            TakeOutcome::Money(amount) => {
                // `sub_52C360`: деньги на курсор не уходят, зачисляются в кошелёк.
                self.trade.purse.set(self.trade.purse.amount() + amount);
                self.tech_note(format!("подобрано {amount} монет"));
            }
            TakeOutcome::Nothing => {}
        }
    }

    /// Клик по слоту инвентаря с предметом на курсоре: по исходу `drop_into` — свой обработчик.
    pub(in crate::level::scene) fn drop_held_into_inventory(
        &mut self,
        layout: &crate::logic::slot_view::SlotLayout,
        index: usize,
        held: crate::logic::slot_drag::Held,
        (x, y): (i32, i32),
    ) {
        // YOLO «извлечение имплантов»: новый имплант поверх установленного — то же извлечение, что клик по нему, и спрашивается так же. Раньше обмен молча уничтожал старый имплант (промах мышью стоил импланта). «Нет» — имплант остаётся на курсоре, «да» — старый извлечён, новый лёг на его место.
        if matches!(held.item, carried::Carried::Implant(_)) {
            self.inventory.held = Some(held);
            if self.try_ask_implant_extraction(layout, index, (x, y), true) {
                return;
            }
            let Some(back) = self.inventory.held.take() else {
                return;
            };
            self.drop_held_into_inventory_now(layout, index, back, (x, y));
            return;
        }
        self.drop_held_into_inventory_now(layout, index, held, (x, y));
    }

    /// Сброс без вопроса об извлечении: по исходу `drop_into` — свой обработчик.
    fn drop_held_into_inventory_now(
        &mut self,
        layout: &crate::logic::slot_view::SlotLayout,
        index: usize,
        held: crate::logic::slot_drag::Held,
        (x, y): (i32, i32),
    ) {
        use crate::logic::slot_drag::{self, DropOutcome};

        // Положить: `sub_5B1530` + `sub_5B0650`. Поля сцены берутся раздельно: телу правится инвентарь, а рядом читаются таблицы предметов и боевой режим ([`Self::body_of_mut`]).
        let item_tables = &self.level.item_tables;
        let combat_mode = self.world.combat.current;
        let Some(placement) = Self::body_of_mut(&mut self.world.entities, index) else {
            self.inventory.held = Some(held);
            return;
        };
        let taker = crate::logic::slots::Taker {
            move_points: placement.current_mp.unwrap_or(0),
            wisdom: placement.wisdom + placement.wisdom_bonus,
            strength: placement.effective_strength(),
            can_use_scuba: false, // см. doc-комментарий метода
        };
        let position = placement.position;
        let outcome = slot_drag::drop_into(
            layout,
            &held,
            (x, y),
            &mut placement.inventory,
            item_tables,
            &taker,
            combat_mode,
        );
        // ≙ `UsualSoundDecorator` слот 7 `sub_5B1840` (из `SEController::slot3` `sub_5B26F0`): звук пары «положить» ПРИЁМНИКА при успехе; отказ — `sub_5B27D0` (cue 18, коды 7/8 — 19); промах — молчание. Полевой доступ, не метод: `placement` держит `self.world.entities`.
        if let Some(variant) =
            crate::logic::logic_sounds::drop_cue(&self.voices.logic_sounds, layout, &outcome)
                .map(str::to_owned)
        {
            self.audio
                .sound
                .play_ui_oneshot(sound::GROUP_LOGIC_2D, &variant);
        }
        let drop = HeldDrop {
            layout,
            index,
            held: &held,
        };
        match outcome {
            // Ячейка приходит ОТ `drop_into` (`0x484E00`: клик её и посчитал), а не считается здесь второй раз — иначе два вычисления одной величины разъехались бы при первой же правке любого.
            DropOutcome::Placed {
                slot,
                group,
                cell,
                mp_spent,
            } => {
                placement.current_mp = placement
                    .current_mp
                    .map(|mp| crate::logic::movepoints::spend_mp(mp, mp_spent, combat_mode));
                self.inventory_drop_placed(&drop, slot, group, cell, mp_spent);
            }
            DropOutcome::Merged {
                into_slot,
                group,
                cell,
                merge,
                mp_spent,
            } => {
                placement.current_mp = placement
                    .current_mp
                    .map(|mp| crate::logic::movepoints::spend_mp(mp, mp_spent, combat_mode));
                self.inventory_drop_merged(&drop, into_slot, group, cell, merge);
            }
            DropOutcome::Swapped {
                evicted,
                slot,
                group,
                cell,
                mp_spent,
            } => {
                placement.current_mp = placement
                    .current_mp
                    .map(|mp| crate::logic::movepoints::spend_mp(mp, mp_spent, combat_mode));
                self.inventory_drop_swapped(&drop, evicted, slot, group, cell);
            }
            DropOutcome::Refused(refusal) => {
                // `sub_5B1530` вернул 0: предмет остаётся на курсоре как есть, оригинал никуда его не убирает и не возвращает на старое место.
                let key = crate::logic::slots::refusal_message(refusal).unwrap_or("");
                self.inventory.held = Some(held);
                self.tech_note(format!("не влезает: {key}"));
            }
            DropOutcome::Missed => {
                self.inventory.held = Some(held);
            }
            // Патроны с курсора засыпаны в журнал ствола из слота рук (`HandsSlotStrategy`, `sub_5B1300` → `sub_5B1890`): списать `mp2reload` БЕЗУСЛОВНО (гейт ОД внутри `drop_into` пройден — вне боя он молчит, списание остаётся), курсор оставить с остатком или вынутым старым журналом.
            DropOutcome::WeaponLoad { mp_spent, cursor } => {
                placement.current_mp = placement
                    .current_mp
                    .map(|mp| crate::logic::movepoints::spend_mp(mp, mp_spent, combat_mode));
                self.inventory_drop_weapon_load(mp_spent, cursor);
            }
            // Отказ загрузки (`sub_5B1890` ответил 0 при сложившейся паре «патрон + ствол»): журнал НЕ тронут, раунды никуда не переехали — «оружие заряжено» лгало бы. Квирк оригинала сохранён: дебет `mp2reload` уже сделан (`sub_5B1300` списывает ДО `sub_5B1890` и его нулевой ответ отбрасывает), пачка остаётся на курсоре. Причина — в ленту: у оригинала сообщений о загрузке нет (ключа `str_res` нет), эта строка — подсказка порта игроку.
            DropOutcome::WeaponLoadRefused { mp_spent, reason } => {
                placement.current_mp = placement
                    .current_mp
                    .map(|mp| crate::logic::movepoints::spend_mp(mp, mp_spent, combat_mode));
                self.inventory.held = Some(held);
                self.inventory_weapon_load_refused(reason);
            }
            DropOutcome::NoStorage { group } => {
                self.inventory_drop_no_storage(layout, held, group, position);
            }
        }
    }

    /// Исход «положен» в инвентаре: запомнить ячейку, применить имплант.
    fn inventory_drop_placed(
        &mut self,
        drop: &HeldDrop<'_>,
        slot: usize,
        group: usize,
        cell: crate::logic::slots::Placed,
        mp_spent: i32,
    ) {
        self.inventory.cells.remember(group, slot, cell);
        // ≙ `sub_516F50`: размещение в группе 6 предмета kind 8 применяет его эффект к живым каналам `A` ТЕМ ЖЕ вызовом, что кладёт предмет (`0x51706B..0x51709E`: проверки группы/типа и `sub_516CD0` внутри одной операции размещения).
        if drop.is_implant_group(group) {
            self.apply_implant_writer(drop.index, &drop.held.item);
        }
        self.tech_note(format!("предмет лёг в слот {slot} (-{mp_spent} ОЗ)"));
    }

    /// Исход «слит со стопкой» в инвентаре: остаток при частичном слиянии остаётся на курсоре.
    fn inventory_drop_merged(
        &mut self,
        drop: &HeldDrop<'_>,
        into_slot: usize,
        group: usize,
        cell: crate::logic::slots::Placed,
        merge: crate::logic::slots::Merge,
    ) {
        // Приёмник никуда не переехал: запись лишь подтверждает его ячейку.
        self.inventory.cells.remember(group, into_slot, cell);
        if merge.consumed {
            self.tech_note("стопка слилась целиком");
        } else {
            // `Merge::changed` без `consumed`: оба предмета уже изменены оригиналом (ловушка `sub_5B2F50`, см. модуль `slots`), остаток остаётся на курсоре с новым счётчиком.
            let mut remainder = drop.held.clone();
            if let carried::Carried::Ammo { count, .. } = &mut remainder.item {
                *count = Some(merge.source);
            }
            self.inventory.held = Some(remainder);
            self.tech_note("стопка приняла только часть -- остаток на курсоре");
        }
    }

    /// Исход «своп» в инвентаре: вытесненный уезжает на курсор, имплант применяется.
    fn inventory_drop_swapped(
        &mut self,
        drop: &HeldDrop<'_>,
        evicted: crate::logic::slot_drag::Held,
        slot: usize,
        group: usize,
        cell: crate::logic::slots::Placed,
    ) {
        let icon = evicted.icon.clone();
        // Вытесненный уехал на курсор: его запись гасится ДО записи нового хозяина ячейки (у свопа обычно тот же слот, порядок важен).
        self.inventory
            .cells
            .forget(evicted.from_group, evicted.from_slot);
        self.inventory.cells.remember(group, slot, cell);
        self.inventory.held = Some(evicted);
        // Своп ТОЖЕ размещает: `sub_5B1CF0` доходит до общего размещения (`sub_516F50` срабатывает и здесь). Обратного писателя в корпусе нет, поэтому бонус вытесненного импланта не откатывается ([`PopulationPlacement::receive_implant_bonus`]).
        if drop.is_implant_group(group) {
            // YOLO «извлечение имплантов»: вытесненный имплант — тоже извлечённый, те же последствия (вопроса нет: обмен игрок сделал сам).
            if crate::core::yolo_gear::implant_extraction() {
                // Вытесненный имплант уничтожается, как и вынутый вручную: на курсор он не попадает.
                if let Some(evicted) = self.inventory.held.take() {
                    let effect = self.implant_effect_of(&evicted.item);
                    self.apply_implant_extraction(drop.index, effect);
                }
            }
            self.apply_implant_writer(drop.index, &drop.held.item);
        }
        self.tech_note(format!("своп: на курсоре теперь {icon}"));
    }

    /// Исход «патроны засыпаны в ствол»: курсор — остаток или вынутый старый журнал.
    fn inventory_drop_weapon_load(&mut self, mp_spent: i32, cursor: Option<carried::Carried>) {
        let item_tables = &self.level.item_tables;
        self.inventory.held = cursor.map(|item| crate::logic::slot_drag::Held {
            footprint: crate::logic::slots::footprint(&item, item_tables).unwrap_or((1, 1)),
            icon: crate::logic::slot_view::icon_path(&item, item_tables)
                .unwrap_or_else(|| crate::logic::slot_view::WRONG_IMAGE.to_owned()),
            item,
            // Источник сброса различает только землю (`slot_drag::source_of`); руки — не земля при любом индексе.
            from_group: 0,
            from_slot: 0,
            grab: (0, 0),
        });
        match &self.inventory.held {
            Some(held_back) => {
                let icon = held_back.icon.clone();
                self.tech_note(format!(
                    "оружие заряжено (-{mp_spent} ОЗ), на курсоре: {icon}"
                ));
            }
            None => {
                self.tech_note(format!("оружие заряжено (-{mp_spent} ОЗ)"));
            }
        }
    }

    /// Исход «загрузка отклонена»: подсказка игроку в ленту (курсор уже возвращён).
    fn inventory_weapon_load_refused(&mut self, reason: crate::logic::slot_drag::LoadRefusal) {
        let why = match reason {
            crate::logic::slot_drag::LoadRefusal::ForeignMagazine { loaded } => {
                format!(
                    "в журнале {loaded} — не тот патрон; сначала разряди \
                     (кнопка «Разрядить»)"
                )
            }
            crate::logic::slot_drag::LoadRefusal::UntrackedMagazine => {
                "журнал без счётчика — загрузка невозможна".to_owned()
            }
        };
        self.tech_note(why);
    }

    /// Исход «нет хранилища» в инвентаре: земля или предмет остаётся на курсоре.
    fn inventory_drop_no_storage(
        &mut self,
        layout: &crate::logic::slot_view::SlotLayout,
        held: crate::logic::slot_drag::Held,
        group: usize,
        position: [f32; 3],
    ) {
        use crate::logic::slots::StrategyKind;

        let kind = layout.groups.get(group).map(|view| view.strategy.kind);
        if kind == Some(StrategyKind::Ground) {
            let icon = held.icon.clone();
            self.objects.drops.add(held.item.clone(), position);
            // Укладка на землю — пара (11, `drop_to_ground` → `interface/ground`); {ВЫВ} потребитель пары в образе не прочитан (см. `logic::logic_sounds`).
            if let Some(variant) = self
                .voices
                .logic_sounds
                .put_variant_for_id(6)
                .map(str::to_owned)
            {
                self.audio
                    .sound
                    .play_ui_oneshot(sound::GROUP_LOGIC_2D, &variant);
            }
            self.tech_note(format!("предмет брошен на землю: {icon}"));
        } else {
            // `S_TRADE` не привязан в `INVENTORY_SLOT_BINDINGS` и с этого экрана недостижим; если это когда-нибудь изменится, предмет остаётся на курсоре, а не пропадает молча.
            self.inventory.held = Some(held);
        }
    }

    /// ≙ `sub_516F50(H, group, item)` — писатель имплантов: предмет kind 8 (`ImplantThing`, ≙ [`carried::Carried::Implant`]), размещённый в группе 6 (`S_IMPLANT`), читает из info тип и величину и проводит их в живые каналы `A` через [`PopulationPlacement::receive_implant_bonus`](crate::logic::placement::PopulationPlacement::receive_implant_bonus) ≙ `sub_516CD0`. Для прочих предметов, импланта без величины (`basic_effect = None` — «-» таблицы, не ноль) и с незнакомым типом эффекта (у `sub_516CD0` нет ветки умолчания) ничего не делает. Проверка `status` отсутствует нарочно — её нет и у оригинала (`0x516F50` читает только тип/величину; «классификация предмета должна произойти выше»); на шипнутых данных ненаблюдаемо: все 12 строк `equipment.txt` с эффектом на носимом `amplifier` несут `status = always`.
    pub(in crate::level::scene) fn apply_implant_writer(
        &mut self,
        index: usize,
        item: &carried::Carried,
    ) {
        if !matches!(item, carried::Carried::Implant(_)) {
            return;
        }
        let Some(info) = item.equipment(&self.level.item_tables) else {
            return;
        };
        let Some(channel) = crate::logic::implants::effect_channel(&info.basic_effect_type) else {
            return;
        };
        let Some(amount) = info.basic_effect else {
            return;
        };
        if let Some(placement) = self.try_body_mut(index) {
            placement.receive_implant_bonus(channel, amount);
        }
    }

    /// Клик `TradeScreen` — тот же цикл «клик взял, клик положил», что [`Self::click_inventory_slot`], над [`Self::trade_layout`] вместо [`Self::inventory_layout`]. Отдельным методом, а не внутри того: у `TradeScreen` ДВЕ строки `None`-группы (`S_TRADE`, `S_GROUND`) против одной у `InventoryScreen`, поэтому каждая ветка `NoStorage` требует третьего плеча, которого у брата нет, а прикручивать его к доказанному методу значило бы ровно то прикосновение, которое запрещает бриф («`logic/slot_drag.rs` … читай оба перед работой», не «переписывай»).
    pub(in crate::level::scene) fn click_trade_slot(&mut self, x: i32, y: i32) {
        let Some(index) = self.world.selected else {
            return;
        };
        let Some(layout) = self.trade_layout() else {
            return;
        };

        match self.inventory.held.take() {
            None => self.pick_up_trade_slot(&layout, index, (x, y)),
            Some(held) => self.drop_held_into_trade(&layout, index, held, (x, y)),
        }
    }

    /// Клик по слоту торговли с пустым курсором: взять с земли, с прилавка или из кармана.
    fn pick_up_trade_slot(
        &mut self,
        layout: &crate::logic::slot_view::SlotLayout,
        index: usize,
        (x, y): (i32, i32),
    ) {
        use crate::logic::slot_drag::{self, TakeOutcome};
        use crate::logic::slot_view::SlotHit;
        use crate::logic::slots::StrategyKind;

        let Some(hit) = layout.hit(x, y) else {
            return;
        };
        let SlotHit::Item { group, item } = hit else {
            return;
        };
        let kind = layout.groups.get(group).map(|view| view.strategy.kind);
        match kind {
            Some(StrategyKind::Ground) => {
                self.take_from_ground(layout, index, group, item, (x, y));
                return;
            }
            Some(StrategyKind::Market) => {
                self.take_from_counter(layout, group, item, (x, y));
                return;
            }
            _ => {}
        }
        // См. `Self::click_inventory_slot`: то же гашение записи об ушедшем слоте, только над `Self::trade_cells`.
        let source_slot = layout
            .groups
            .get(group)
            .and_then(|view| view.items.get(item))
            .map(|slot_item| slot_item.inventory_slot);
        let Some(placement) = self.try_body_mut(index) else {
            return;
        };
        let outcome = slot_drag::take(layout, hit, &mut placement.inventory, (x, y));
        // Тот же декоратор Take, что у инвентарного брата выше.
        if let Some(def) = layout.groups.get(group).map(|view| view.strategy) {
            self.play_take_cue(def, &outcome);
        }
        if !matches!(outcome, TakeOutcome::Nothing) {
            if let Some(slot) = source_slot {
                self.trade.cells.forget(group, slot);
            }
        }
        match outcome {
            TakeOutcome::Took(held) => {
                let icon = held.icon.clone();
                self.inventory.held = Some(held);
                // «на курсоре: {icon}» показывает ПУТЬ К РЕСУРСУ — добавка порта (живого отправителя в ленту у оригинала нет); диагностика, только stderr.
                self.tech_note(format!("на курсоре: {icon}"));
            }
            TakeOutcome::Money(amount) => {
                self.trade.purse.set(self.trade.purse.amount() + amount);
                self.tech_note(format!("подобрано {amount} монет"));
            }
            TakeOutcome::Nothing => {}
        }
    }

    /// Клик по слоту торговли с предметом на курсоре: положить, слить, поменять, отказать; по исходу — свой обработчик.
    fn drop_held_into_trade(
        &mut self,
        layout: &crate::logic::slot_view::SlotLayout,
        index: usize,
        held: crate::logic::slot_drag::Held,
        (x, y): (i32, i32),
    ) {
        use crate::logic::slot_drag::{self, DropOutcome};

        // Раздельное заимствование полей — как у брата-обработчика выше.
        let item_tables = &self.level.item_tables;
        let combat_mode = self.world.combat.current;
        let Some(placement) = Self::body_of_mut(&mut self.world.entities, index) else {
            self.inventory.held = Some(held);
            return;
        };
        let taker = crate::logic::slots::Taker {
            move_points: placement.current_mp.unwrap_or(0),
            wisdom: placement.wisdom + placement.wisdom_bonus,
            strength: placement.effective_strength(),
            can_use_scuba: false, // см. doc-комментарий `Self::click_inventory_slot`
        };
        let position = placement.position;
        let outcome = slot_drag::drop_into(
            layout,
            &held,
            (x, y),
            &mut placement.inventory,
            item_tables,
            &taker,
            combat_mode,
        );
        // Декоратор Put `sub_5B1840` — как у брата выше (у этого экрана своя раскладка с прилавком, звук берётся у группы-приёмника); полевой доступ: `placement` держит `self.world.entities`.
        if let Some(variant) =
            crate::logic::logic_sounds::drop_cue(&self.voices.logic_sounds, layout, &outcome)
                .map(str::to_owned)
        {
            self.audio
                .sound
                .play_ui_oneshot(sound::GROUP_LOGIC_2D, &variant);
        }
        match outcome {
            // Ячейка — из `drop_into`, в СКЛЕЕННОЙ нумерации групп (`Self::trade_layout` перенумеровала карманы, и `drop_into` отвечает в ней же); обратный перевод делает `CellMemory::rebased` при следующей сборке.
            DropOutcome::Placed {
                slot,
                group,
                cell,
                mp_spent,
            } => {
                placement.current_mp = placement
                    .current_mp
                    .map(|mp| crate::logic::movepoints::spend_mp(mp, mp_spent, combat_mode));
                self.trade_drop_placed(slot, group, cell, mp_spent);
            }
            DropOutcome::Merged {
                into_slot,
                group,
                cell,
                merge,
                mp_spent,
            } => {
                placement.current_mp = placement
                    .current_mp
                    .map(|mp| crate::logic::movepoints::spend_mp(mp, mp_spent, combat_mode));
                self.trade_drop_merged(&held, into_slot, group, cell, merge);
            }
            DropOutcome::Swapped {
                evicted,
                slot,
                group,
                cell,
                mp_spent,
            } => {
                placement.current_mp = placement
                    .current_mp
                    .map(|mp| crate::logic::movepoints::spend_mp(mp, mp_spent, combat_mode));
                self.trade_drop_swapped(evicted, slot, group, cell);
            }
            DropOutcome::Refused(refusal) => {
                let key = crate::logic::slots::refusal_message(refusal).unwrap_or("");
                self.inventory.held = Some(held);
                self.tech_note(format!("не влезает: {key}"));
            }
            DropOutcome::Missed => {
                self.inventory.held = Some(held);
            }
            // Недостижимо на этом экране: загрузка патронов живёт в группе рук (`StrategyKind::Hands`), а раскладка торговли рук не содержит (`TRADE_SLOT_BINDINGS`). Предмет остаётся на курсоре, как при любом отказе, а не исчезает молча.
            DropOutcome::WeaponLoad { .. } | DropOutcome::WeaponLoadRefused { .. } => {
                self.inventory.held = Some(held);
            }
            DropOutcome::NoStorage { group } => {
                self.trade_drop_no_storage(layout, index, held, group, position);
            }
        }
    }

    /// Исход «положен» на экране торговли: запомнить ячейку.
    fn trade_drop_placed(
        &mut self,
        slot: usize,
        group: usize,
        cell: crate::logic::slots::Placed,
        mp_spent: i32,
    ) {
        self.trade.cells.remember(group, slot, cell);
        self.tech_note(format!("предмет лёг в слот {slot} (-{mp_spent} ОЗ)"));
    }

    /// Исход «слит со стопкой» на экране торговли: остаток при частичном слиянии остаётся на курсоре.
    fn trade_drop_merged(
        &mut self,
        held: &crate::logic::slot_drag::Held,
        into_slot: usize,
        group: usize,
        cell: crate::logic::slots::Placed,
        merge: crate::logic::slots::Merge,
    ) {
        self.trade.cells.remember(group, into_slot, cell);
        if merge.consumed {
            self.tech_note("стопка слилась целиком");
        } else {
            let mut remainder = held.clone();
            if let carried::Carried::Ammo { count, .. } = &mut remainder.item {
                *count = Some(merge.source);
            }
            self.inventory.held = Some(remainder);
            self.tech_note("стопка приняла только часть -- остаток на курсоре");
        }
    }

    /// Исход «своп» на экране торговли: вытесненный уезжает на курсор.
    fn trade_drop_swapped(
        &mut self,
        evicted: crate::logic::slot_drag::Held,
        slot: usize,
        group: usize,
        cell: crate::logic::slots::Placed,
    ) {
        let icon = evicted.icon.clone();
        self.trade
            .cells
            .forget(evicted.from_group, evicted.from_slot);
        self.trade.cells.remember(group, slot, cell);
        self.inventory.held = Some(evicted);
        self.tech_note(format!("своп: на курсоре теперь {icon}"));
    }

    /// Исход «нет хранилища» на экране торговли: земля, прилавок или предмет остаётся на курсоре.
    fn trade_drop_no_storage(
        &mut self,
        layout: &crate::logic::slot_view::SlotLayout,
        index: usize,
        held: crate::logic::slot_drag::Held,
        group: usize,
        position: [f32; 3],
    ) {
        use crate::logic::slots::StrategyKind;

        let kind = layout.groups.get(group).map(|view| view.strategy.kind);
        match kind {
            Some(StrategyKind::Ground) => {
                let icon = held.icon.clone();
                self.objects.drops.add(held.item.clone(), position);
                // Как у инвентарного брата — `drop_to_ground`.
                if let Some(variant) = self
                    .voices
                    .logic_sounds
                    .put_variant_for_id(6)
                    .map(str::to_owned)
                {
                    self.audio
                        .sound
                        .play_ui_oneshot(sound::GROUP_LOGIC_2D, &variant);
                }
                self.tech_note(format!("предмет брошен на землю: {icon}"));
            }
            Some(StrategyKind::Market) => {
                // `S_TRADE`: `MarketSlotDecorator` слоты 5/7 — сброс в зону продажи; пересчёт `sale_cost` у `sub_589230` — это `Self::sync_in_game_screens` порта (пересчитывается каждый кадр, не пушится отсюда). Вместе с предметом запоминается, КТО его выложил (`index` — выделенный в момент клика; `589060`): возврат непроданного идёт ему, а не «нынешнему выделенному» при закрытии.
                let icon = held.icon.clone();
                self.trade.counter.push(CounterLot {
                    owner: index,
                    item: held.item.clone(),
                });
                // Укладка на прилавок удалась — «положить» пары прилавка (13, `drop_to_market` → `interface/market`).
                if let Some(variant) = self
                    .voices
                    .logic_sounds
                    .put_variant_for_id(7)
                    .map(str::to_owned)
                {
                    self.audio
                        .sound
                        .play_ui_oneshot(sound::GROUP_LOGIC_2D, &variant);
                }
                self.tech_note(format!("на прилавок: {icon}"));
            }
            _ => {
                self.inventory.held = Some(held);
            }
        }
    }

    /// Собственный `Take` у `S_TRADE` — зеркало [`Self::take_from_ground`] для прилавка. За `S_TRADE` тоже нет [`crate::logic::death::Inventory`], только [`TradeUi::counter`], поэтому [`crate::logic::slot_drag::take`] тут так же неприменим — и предиката отказа нет по той же причине: `CanAccept` спрашивает только `Drop`.
    pub(in crate::level::scene) fn take_from_counter(
        &mut self,
        layout: &crate::logic::slot_view::SlotLayout,
        group: usize,
        item: usize,
        cursor: (i32, i32),
    ) {
        let Some(slot_item) = layout
            .groups
            .get(group)
            .and_then(|view| view.items.get(item))
        else {
            return;
        };
        let counter_index = slot_item.inventory_slot;
        if counter_index >= self.trade.counter.len() {
            return;
        }
        let icon = self.inventory.lift(
            self.trade.counter.remove(counter_index).item,
            group,
            counter_index,
            slot_item,
            cursor,
        );
        // Приём у прилавка удался: звук пары «взять» стратегии прилавка (12, `drag_from_market` → `interface/pickup`). Точка `Take` прилавка живёт в сцене, а не в `slot_drag`, поэтому звук играет здесь, как играл бы декоратор прилавка у оригинала.
        if let Some(variant) = self
            .voices
            .logic_sounds
            .take_variant_for_id(7)
            .map(str::to_owned)
        {
            self.audio
                .sound
                .play_ui_oneshot(sound::GROUP_LOGIC_2D, &variant);
        }
        self.tech_note(format!("снято с прилавка: {icon}"));
    }

    /// Земля — особый случай `Take`. У `S_GROUND` нет собственного [`crate::logic::death::Inventory`] (группу [`Self::inventory_layout`] собирает заново из [`WorldObjects::drops`] каждый кадр, [`Self::ground_under`]), поэтому [`crate::logic::slot_drag::take`] буквально неприменим: он умеет вынимать только из живого `Inventory`. Оригинал при взятии ничего не проверяет (только `Drop` зовёт `CanAccept`), предиката отказа здесь и нет — только снятие с земли на курсор.
    pub(in crate::level::scene) fn take_from_ground(
        &mut self,
        layout: &crate::logic::slot_view::SlotLayout,
        body_index: usize,
        group: usize,
        item: usize,
        cursor: (i32, i32),
    ) {
        let Some(placement) = self.try_body(body_index) else {
            return;
        };
        let Some(slot_item) = layout
            .groups
            .get(group)
            .and_then(|view| view.items.get(item))
        else {
            return;
        };
        let ground_index = slot_item.inventory_slot;
        let entries = self.ground_entries_under(placement);
        let Some((entry, ground_item)) = entries.get(ground_index).cloned() else {
            return;
        };
        // В журнал — имя предмета, а не путь картинки.
        let shown = ground_item.shown_name(&self.level.item_tables).to_owned();
        // Взятие с земли (пол/ящик/полка трупа) прошло — все ветки ниже безусловны и успешны, звук пары земли `drag_from_ground` (10, `interface/pickup`) играется один раз здесь. ⚠️ Сам `GroundSoundDecorator` cue-таблицей не играет (его слоты 5/7 зовут чужой объект, `sub_5B0F80`/`sub_5B12C0`); пара зарегистрирована фабрикой, её потребитель в образе не прочитан (кандидаты `sub_56E200`/`sub_56E240`) — {ВЫВ}, подробнее в доке `logic::logic_sounds`.
        if let Some(variant) = self
            .voices
            .logic_sounds
            .take_variant_for_id(6)
            .map(str::to_owned)
        {
            self.audio
                .sound
                .play_ui_oneshot(sound::GROUP_LOGIC_2D, &variant);
        }
        // Активна полка ЯЩИКА: предмет уходит из [`InventoryUi::storebox`], а не из реестра пола. Деньги и тут не ходят на курсоре: зачисляются в кошелёк отряда (`sub_52C360`, тот же исход `TakeOutcome::Money`, что у денег со слотов).
        if self.inventory.storebox_open && self.inventory.storebox.is_some() {
            let Some(state) = &mut self.inventory.storebox else {
                return;
            };
            if let carried::Carried::Money(Some(amount)) = ground_item {
                state.items.remove(ground_index);
                self.trade.deposit(amount);
                self.tech_note(format!("подобрано {amount} монет"));
            } else {
                let taken = state.items.remove(ground_index);
                let icon = self
                    .inventory
                    .lift(taken, group, ground_index, slot_item, cursor);
                self.tech_note(format!(
                    "взято из ящика: {}",
                    if shown.is_empty() { &icon } else { &shown }
                ));
            }
            return;
        }
        // Активна полка ТРУПА (`UsualGround` окна `sub_572110`): запись реестра освобождается, деньги идут в кошелёк отряда (`sub_52C360`), вещь встаёт на курсор. У оригинала `GroundBin` окна — DragDrop-стратегия, и деньги (kind 64) на курсоре не ходят нигде.
        if self.inventory.corpse_shelf.is_some() {
            self.take_corpse_shelf_item(entry, ground_item);
            return;
        }
        // Деньги с ПОЛА тоже не ходят на курсор («kind 64 не ходит на курсоре нигде»): полки ящика и трупа платят в кошелёк (`sub_52C360`), ветка пола замыкает тройку (деньги на нижней полке листа персонажа кликом не брались).
        if let carried::Carried::Money(Some(amount)) = ground_item {
            self.objects.drops.take(entry);
            self.trade.deposit(amount);
            self.tech_note(format!("подобрано {amount} монет"));
            return;
        }
        self.objects.drops.take(entry);
        let icon = self
            .inventory
            .lift(ground_item, group, ground_index, slot_item, cursor);
        self.tech_note(format!(
            "поднято с земли: {}",
            if shown.is_empty() { &icon } else { &shown }
        ));
    }

    /// Хвост взятия с полки трупа — общий для клика по слоту `S_GROUND` ([`Self::take_from_ground`]) и шва харнесса ([`Self::debug_take_from_corpse_shelf`]). Деньги (kind 64) — в кошелёк отряда (`sub_52C360`, тот же исход, что у денег со слотов и полки ящика); вещь — на курсор (у мирового взятия нет раскладки-источника, `from_group`/`from_slot` = 0 — прецедент `WeaponLoad` в `Self::handle_drop`).
    pub(in crate::level::scene) fn take_corpse_shelf_item(
        &mut self,
        entry: usize,
        ground_item: carried::Carried,
    ) {
        if let carried::Carried::Money(Some(amount)) = ground_item {
            self.objects.drops.take(entry);
            self.trade.deposit(amount);
            self.tech_note(format!("подобрано {amount} монет"));
            return;
        }
        let item_tables = self.level.item_tables.clone();
        let shown = ground_item.shown_name(&item_tables).to_owned();
        let held = crate::logic::slot_drag::Held {
            footprint: crate::logic::slots::footprint(&ground_item, &item_tables).unwrap_or((1, 1)),
            icon: crate::logic::slot_view::icon_path(&ground_item, &item_tables)
                .unwrap_or_else(|| crate::logic::slot_view::WRONG_IMAGE.to_owned()),
            item: ground_item,
            from_group: 0,
            from_slot: 0,
            grab: (0, 0),
        };
        self.objects.drops.take(entry);
        let icon = held.icon.clone();
        self.inventory.held = Some(held);
        self.tech_note(format!(
            "поднято с земли: {}",
            if shown.is_empty() { &icon } else { &shown }
        ));
    }

    /// Забрать из активного окна-хранилища ПРЯМО В РЮКЗАК бойца — общая цепочка [`Self::pick_up_from_ground`] (`facts_for` → `can_take` → `mp_cost` → `insert`, группа «рюкзак»); деньги — в кошелёк отряда (`sub_52C360`). Клик по полке в окне ведёт предмет на курсор (тот же тракт, что у пола — [`Self::take_from_ground`]); этот вход — однобаночный подъём, смысл как у `KeyZ` для пола.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub(in crate::level::scene) fn take_from_box(&mut self, index: usize) -> bool {
        if self.player_input_locked() {
            return false;
        }
        let Some(item) = self
            .inventory
            .storebox
            .as_ref()
            .and_then(|state| state.items.first())
            .cloned()
        else {
            return false;
        };
        if let carried::Carried::Money(Some(amount)) = item {
            let Some(state) = &mut self.inventory.storebox else {
                return false;
            };
            state.items.remove(0);
            let before = self.trade.deposit(amount);
            eprintln!(
                "kdr level {}: taken from the box: money({amount}) -- purse {before} -> {}",
                self.level.name,
                self.trade.purse.amount()
            );
            self.tech_note(format!("подобрано {amount} монет"));
            return true;
        }
        let Some(placement) = self.try_body(index) else {
            return false;
        };
        let Some(facts) = crate::logic::slots::facts_for(&item, &self.level.item_tables) else {
            eprintln!(
                "kdr level {}: body #{index} cannot weigh {item:?} -- no item-table record",
                self.level.name
            );
            return false;
        };
        let taker = crate::logic::slots::Taker {
            move_points: placement.current_mp.unwrap_or(0),
            wisdom: placement.wisdom + placement.wisdom_bonus,
            strength: placement.effective_strength(),
            can_use_scuba: false,
        };
        let group = crate::logic::death::Group::Backpack;
        let refusal = crate::logic::slots::can_take(
            crate::logic::slots::Source::Ground,
            &taker,
            &facts,
            group.code(),
            false,
            self.world.combat.current,
        );
        if !refusal.allowed() {
            let key = crate::logic::slots::refusal_message(refusal).unwrap_or("");
            eprintln!(
                "kdr level {}: body #{index} refuses {item:?} -- {refusal:?} ({key}) -- sub_527F80",
                self.level.name
            );
            return false;
        }
        let cost = crate::logic::slots::mp_cost(
            crate::logic::slots::Source::Ground,
            group.code(),
            facts.kind,
            facts.weight,
            facts.equip,
            false,
        );
        let Some(placement) = self.try_body_mut(index) else {
            return false;
        };
        placement.current_mp = placement.current_mp.map(|mp| mp - cost);
        let slot = match placement.inventory.insert(group, item.clone()) {
            Ok(slot) => slot,
            Err(full) => {
                eprintln!(
                    "kdr level {}: body #{index} has nowhere to put {item:?}: {full}",
                    self.level.name
                );
                return false;
            }
        };
        if let Some(state) = &mut self.inventory.storebox {
            state.items.remove(0);
        }
        eprintln!(
            "kdr level {}: body #{index} took {item:?} from the box into slot {slot} for {cost} MP \
             (weight {:.2} kg) -- sub_5275C0",
            self.level.name, facts.weight
        );
        true
    }
}

/// Общий вход обработчиков исхода сброса на экране инвентаря: раскладка, выделенное тело и предмет с курсора.
struct HeldDrop<'a> {
    layout: &'a crate::logic::slot_view::SlotLayout,
    index: usize,
    held: &'a crate::logic::slot_drag::Held,
}

impl HeldDrop<'_> {
    /// Группа — имплантная (`StrategyKind::Implant`).
    fn is_implant_group(&self, group: usize) -> bool {
        self.layout
            .groups
            .get(group)
            .is_some_and(|view| view.strategy.kind == crate::logic::slots::StrategyKind::Implant)
    }
}
